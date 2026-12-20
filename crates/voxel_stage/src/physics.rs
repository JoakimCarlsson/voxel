//! The physics of the stage: the world that simulates its bodies, the rigid
//! and static bodies attached to entities, the fixed step with its destruction
//! pass, and the destruction settings and results.
//!
//! The world is created empty and owns no worker thread until a step asks for
//! one, so a stage that never steps, such as the editor's, costs nothing.

use std::mem;

use voxel_grid::Fracture;
use voxel_math::Vec3;
use voxel_physics::World;
use voxel_physics::body::{Rigid, RigidHandle, Static, StaticHandle};
use voxel_scene::{
    Bodies, Break, ComponentKind, DestructionStats, Settings as DestructionSettings, Split,
};
use voxel_slot::Handle;

use crate::analysis::{Analyst, Done};
use crate::destruction::StageHost;
use crate::error::StageError;
use crate::handle_set::HandleSet;
use crate::stage::Stage;

/// The height, in metres, below which a voxel body that is still falling is
/// destroyed: nothing is ever there to stop it, and it would otherwise cost a
/// step and a place in the render volume for as long as the scene runs.
pub const LOWEST_BODY_HEIGHT: f32 = -100.0;

/// The destruction settings a stage starts with.
pub const fn default_destruction_settings() -> DestructionSettings {
    DestructionSettings {
        enabled: true,
        minimum_impact_speed: 2.0,
        stress_falloff_radius: 0.15,
        maximum_damage_radius: 0.4,
    }
}

/// The work the transform cache did, as of the latest resolve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransformStats {
    /// The dirty roots resolved.
    pub dirty: usize,
    /// The transforms marked stale.
    pub invalidated: u64,
    /// The transforms recomputed.
    pub resolved: u64,
    /// The transforms written to their consumers.
    pub synchronized: u64,
    /// The bodies the latest interpolation wrote.
    pub interpolated: usize,
}

/// What the stage keeps for its physics: the world, the voxel body table, the
/// destruction pass's scratch state and the interpolation switches.
pub(crate) struct Simulation {
    /// The bodies and the broadphase.
    pub(crate) world: World,
    /// The voxel bodies.
    pub(crate) table: Bodies,
    /// How impacts destroy voxels.
    pub(crate) settings: DestructionSettings,
    /// The counters of the latest destruction pass.
    pub(crate) stats: DestructionStats,
    /// The splits of the latest destruction pass.
    pub(crate) splits: Vec<Split>,
    /// The voxels the latest destruction pass broke off.
    pub(crate) breaks: Vec<Break>,
    /// The stress fields of the pass in progress.
    pub(crate) damages: Vec<voxel_grid::Damage>,
    /// The holes to carve out of the grid of each stress field of the pass
    /// in progress, each with the pose of the body that owns the grid.
    pub(crate) carves: Vec<Vec<(voxel_math::Transform, voxel_grid::Hole)>>,
    /// The crushes of the grid of each stress field of the pass in progress,
    /// each with the pose of the body that owns the grid.
    pub(crate) crushes: Vec<Vec<(voxel_math::Transform, voxel_grid::Crush)>>,
    /// The fracture the pass in progress keeps.
    pub(crate) fracture: Option<Fracture>,
    /// The thread that works out the fractures a pass starts, once a pass
    /// has started one.
    pub(crate) analyst: Option<Analyst>,
    /// The thread that works out the fractures of the slow lane, those of
    /// the structures that gave way, once a pass has started one.
    pub(crate) slow_analyst: Option<Analyst>,
    /// The thread that works on the structures of the held bodies, once one
    /// was worked on.
    pub(crate) structurer: Option<crate::structure::Structurer>,
    /// The number the next work on a structure is started under.
    pub(crate) next_ticket: u64,
    /// The grid of each structure being worked on, by the number its work
    /// was started under.
    pub(crate) tickets: Vec<(u64, Handle)>,
    /// What the fractures of the pass collected last found, by stress field,
    /// for those not yet asked for.
    pub(crate) prepared: Vec<Option<Done>>,
    /// The collision data the fracture the pass in progress keeps leaves
    /// behind, for what was not handed to a grid yet.
    pub(crate) colliders: crate::analysis::Colliders,
    /// Whether rigid bodies are drawn between their last two poses.
    pub(crate) interpolation: bool,
    /// Whether the render transforms hold interpolated poses.
    pub(crate) interpolation_applied: bool,
    /// The rigid bodies whose two latest recorded poses differ, in index
    /// order: the next step records their pose again even if they have
    /// stopped, so that both poses become the one they rest at.
    pub(crate) moving: Vec<RigidHandle>,
    /// The rigid bodies whose render transforms a frame has yet to write, in
    /// index order: those a step moved, until a frame has drawn them at rest.
    pub(crate) unsettled: Vec<RigidHandle>,
    /// The rigid bodies the latest step visited, in index order: those it
    /// changed and those that were still moving.
    pub(crate) stepped: Vec<RigidHandle>,
    /// The grid of the piece the destruction pass in progress made last,
    /// whose converted palette the next piece of the same source shares.
    pub(crate) last_piece_grid: Handle,
    /// The grids whose cells may have changed since the voxel bodies last
    /// checked their colliders. Every path that hands out the cells of a grid
    /// to be changed adds the grid here.
    pub(crate) edited_grids: HandleSet,
    /// The blows struck since the last destruction pass.
    pub(crate) blows: Vec<voxel_scene::Blow>,
    /// The holes carved since the last destruction pass.
    pub(crate) holes: Vec<voxel_scene::Hole>,
    /// The counters of the transform cache.
    pub(crate) transform_stats: TransformStats,
}

impl Simulation {
    /// An empty simulation with the default settings.
    pub(crate) fn new() -> Self {
        Self {
            world: World::new(),
            table: Bodies::new(),
            settings: default_destruction_settings(),
            stats: DestructionStats::default(),
            splits: Vec::new(),
            breaks: Vec::new(),
            damages: Vec::new(),
            carves: Vec::new(),
            crushes: Vec::new(),
            fracture: None,
            analyst: None,
            slow_analyst: None,
            structurer: None,
            next_ticket: 1,
            tickets: Vec::new(),
            prepared: Vec::new(),
            colliders: crate::analysis::Colliders::default(),
            interpolation: true,
            interpolation_applied: false,
            moving: Vec::new(),
            unsettled: Vec::new(),
            last_piece_grid: Handle::default(),
            stepped: Vec::new(),
            edited_grids: HandleSet::default(),
            blows: Vec::new(),
            holes: Vec::new(),
            transform_stats: TransformStats::default(),
        }
    }
}

/// The world's handle of a stage rigid body handle.
pub(crate) const fn rigid_of(handle: Handle) -> RigidHandle {
    RigidHandle::new(handle.index, handle.generation)
}

/// The world's handle of a stage static body handle.
pub(crate) const fn static_of(handle: Handle) -> StaticHandle {
    StaticHandle::new(handle.index, handle.generation)
}

/// The stage's handle of a world rigid body.
pub(crate) const fn plain_rigid(handle: RigidHandle) -> Handle {
    Handle {
        index: handle.index,
        generation: handle.generation,
    }
}

/// The stage's handle of a world static body.
pub(crate) const fn plain_static(handle: StaticHandle) -> Handle {
    Handle {
        index: handle.index,
        generation: handle.generation,
    }
}

impl Stage {
    /// The physics world. Resolve transforms before reading a body's pose.
    pub const fn physics(&self) -> &World {
        &self.sim.world
    }

    /// The physics world, mutably, after resolving the transforms its bodies
    /// wait for.
    pub fn physics_mut(&mut self) -> &mut World {
        self.resolve_transforms();
        &mut self.sim.world
    }

    /// The entity that owns a component, when it is still live.
    pub(crate) fn live_owner(&self, owner: Handle) -> Handle {
        if self.world.contains(owner) {
            owner
        } else {
            Handle::default()
        }
    }

    /// Fails when the entity already has a voxel, rigid or static body.
    pub(crate) fn require_free_physics_body(&self, entity: Handle) -> Result<(), StageError> {
        if !self.world.contains(entity) {
            return Err(StageError::from(voxel_scene::Error::NotLive));
        }
        for (kind, what) in [
            (ComponentKind::VoxelBody, "a voxel body"),
            (ComponentKind::RigidBody, "a rigid body"),
            (ComponentKind::StaticBody, "a static body"),
        ] {
            if self.find(entity, kind).is_some() {
                return Err(StageError::new(format!("Entity already has {what}")));
            }
        }
        Ok(())
    }

    /// Creates a rigid body on an entity, at the entity's pose.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has a voxel, rigid or static body.
    pub fn create_rigid_body_on(&mut self, entity: Handle) -> Result<Handle, StageError> {
        self.require_free_physics_body(entity)?;
        let handle = plain_rigid(self.sim.world.create_rigid_body());
        self.register(entity, ComponentKind::RigidBody, handle);
        let global = self.entity_global_transform(entity);
        self.sim
            .world
            .rigid_body_mut(rigid_of(handle))
            .set_transform(&global);
        self.refresh_component_active(entity);
        Ok(handle)
    }

    /// Creates a rigid body on a new entity named after it.
    ///
    /// # Errors
    ///
    /// Never in practice; the new entity is always valid.
    pub fn create_rigid_body(&mut self) -> Result<Handle, StageError> {
        let entity = self.create_named_entity("RigidBody")?;
        self.create_rigid_body_on(entity)
    }

    /// Creates a static body on an entity, at the entity's pose.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has a voxel, rigid or static body.
    pub fn create_static_body_on(&mut self, entity: Handle) -> Result<Handle, StageError> {
        self.require_free_physics_body(entity)?;
        let handle = plain_static(self.sim.world.create_static_body());
        self.register(entity, ComponentKind::StaticBody, handle);
        let global = self.entity_global_transform(entity);
        self.sim
            .world
            .static_body_mut(static_of(handle))
            .set_transform(&global);
        self.refresh_component_active(entity);
        Ok(handle)
    }

    /// Creates a static body on a new entity named after it.
    ///
    /// # Errors
    ///
    /// Never in practice; the new entity is always valid.
    pub fn create_static_body(&mut self) -> Result<Handle, StageError> {
        let entity = self.create_named_entity("StaticBody")?;
        self.create_static_body_on(entity)
    }

    /// A rigid body. Resolve transforms before reading its pose.
    pub fn rigid_body(&self, handle: Handle) -> Option<&Rigid> {
        self.sim.world.find_rigid_body(rigid_of(handle))
    }

    /// A rigid body, mutably, after resolving the transforms it waits for.
    pub fn rigid_body_mut(&mut self, handle: Handle) -> Option<&mut Rigid> {
        self.resolve_transforms();
        let body = rigid_of(handle);
        if !self.sim.world.has_rigid_body(body) {
            return None;
        }
        Some(self.sim.world.rigid_body_mut(body))
    }

    /// A static body. Resolve transforms before reading its pose.
    pub fn static_body(&self, handle: Handle) -> Option<&Static> {
        self.sim.world.find_static_body(static_of(handle))
    }

    /// A static body, mutably, after resolving the transforms it waits for.
    pub fn static_body_mut(&mut self, handle: Handle) -> Option<&mut Static> {
        self.resolve_transforms();
        let body = static_of(handle);
        if !self.sim.world.has_static_body(body) {
            return None;
        }
        Some(self.sim.world.static_body_mut(body))
    }

    /// Whether a handle names a live rigid body.
    pub fn has_rigid_body(&self, handle: Handle) -> bool {
        self.sim.world.has_rigid_body(rigid_of(handle))
    }

    /// Whether a handle names a live static body.
    pub fn has_static_body(&self, handle: Handle) -> bool {
        self.sim.world.has_static_body(static_of(handle))
    }

    /// The entity of a rigid body; invalid when it has none.
    pub fn rigid_body_entity(&self, handle: Handle) -> Handle {
        self.live_owner(self.components.owner(ComponentKind::RigidBody, handle))
    }

    /// The entity of a static body; invalid when it has none.
    pub fn static_body_entity(&self, handle: Handle) -> Handle {
        self.live_owner(self.components.owner(ComponentKind::StaticBody, handle))
    }

    /// The rigid body of an entity.
    pub fn find_rigid_body(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::RigidBody)
    }

    /// The static body of an entity.
    pub fn find_static_body(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::StaticBody)
    }

    /// The live rigid bodies.
    pub fn rigid_bodies(&self) -> impl Iterator<Item = Handle> + '_ {
        self.sim
            .world
            .rigid_bodies()
            .iter()
            .map(|h| plain_rigid(*h))
    }

    /// The live static bodies.
    pub fn static_bodies(&self) -> impl Iterator<Item = Handle> + '_ {
        self.sim
            .world
            .static_bodies()
            .iter()
            .map(|h| plain_static(*h))
    }

    /// Removes a rigid body from the world; one that is gone is ignored.
    pub(crate) fn remove_rigid_body(&mut self, handle: Handle) {
        let _ = self.sim.world.destroy_rigid_body(rigid_of(handle));
    }

    /// Removes a static body from the world; one that is gone is ignored.
    pub(crate) fn remove_static_body(&mut self, handle: Handle) {
        let _ = self.sim.world.destroy_static_body(static_of(handle));
    }

    /// Destroys a rigid body. A voxel body's rigid body takes the voxel body
    /// with it.
    pub(crate) fn destroy_rigid_body_component(&mut self, handle: Handle) {
        self.components.clear_pose(handle);
        let owner = self.components.owner(ComponentKind::RigidBody, handle);
        if let Some(body) = self.find(owner, ComponentKind::VoxelBody)
            && self
                .sim
                .table
                .get(body)
                .is_some_and(|value| value.rigid == handle)
        {
            self.destroy_voxel_body(body);
            return;
        }
        self.remove_rigid_body(handle);
        self.unregister(ComponentKind::RigidBody, handle);
    }

    /// Destroys a static body. A voxel body's static body takes the voxel body
    /// with it.
    pub(crate) fn destroy_static_body_component(&mut self, handle: Handle) {
        let owner = self.components.owner(ComponentKind::StaticBody, handle);
        if let Some(body) = self.find(owner, ComponentKind::VoxelBody)
            && self
                .sim
                .table
                .get(body)
                .is_some_and(|value| value.fixed == handle)
        {
            self.destroy_voxel_body(body);
            return;
        }
        self.remove_static_body(handle);
        self.unregister(ComponentKind::StaticBody, handle);
    }

    /// Takes a physics step: the voxel bodies are synchronised, the world is
    /// stepped, the step's impacts become damage, breaks and new bodies, and
    /// the bodies' poses are written to their entities.
    ///
    /// # Errors
    ///
    /// When a step of the destruction pass fails.
    pub fn step_physics(&mut self) -> Result<(), StageError> {
        let seconds = self.sim.world.settings().fixed_step_seconds;
        self.step_water(seconds);
        let mut table = mem::take(&mut self.sim.table);
        let result = table.step(&mut StageHost::new(self));
        self.sim.stats = table.outcome().stats;
        self.sim.breaks.clone_from(&table.outcome().breaks);
        self.sim.table = table;
        self.queue_fallen_bodies();
        result.map_err(|failure| {
            StageError::new(
                failure
                    .message
                    .unwrap_or_else(|| "the physics step failed".to_owned()),
            )
        })
    }

    /// Queues the entities of the dynamic voxel bodies that fell below
    /// [`LOWEST_BODY_HEIGHT`] for destruction. A body gets there by moving or
    /// by being put there, so only the bodies the step visited are looked at:
    /// those it changed and those that were still moving.
    fn queue_fallen_bodies(&mut self) {
        let fallen: Vec<Handle> = self
            .sim
            .stepped
            .iter()
            .filter(|&&handle| {
                self.sim
                    .world
                    .find_rigid_body(handle)
                    .is_some_and(|rigid| rigid.position().y < LOWEST_BODY_HEIGHT)
            })
            .map(|&handle| plain_rigid(handle))
            .filter_map(|rigid| {
                let entity = self.components.owner(ComponentKind::RigidBody, rigid);
                self.find(entity, ComponentKind::VoxelBody)
                    .and_then(|body| self.sim.table.get(body))
                    .is_some_and(|body| body.rigid == rigid)
                    .then_some(entity)
            })
            .collect();
        for entity in fallen {
            if entity.is_valid() {
                let _ = self.queue_destroy_entity(entity);
            }
        }
    }

    /// The destruction settings.
    pub const fn destruction_settings(&self) -> &DestructionSettings {
        &self.sim.settings
    }

    /// The destruction settings, mutably.
    pub const fn destruction_settings_mut(&mut self) -> &mut DestructionSettings {
        &mut self.sim.settings
    }

    /// Strikes the voxel bodies at a point of the world, as an explosion
    /// does: in the next physics step every voxel body within the damage
    /// radius of the point takes the stress an impact of that impulse there
    /// would leave, breaks where its material gives and sheds what comes
    /// loose, which flies along `direction` at no more than `speed` metres a
    /// second. Nothing has to touch the body, and a point in the air does
    /// nothing.
    pub fn strike_voxels(&mut self, point: Vec3, direction: Vec3, impulse: f32, speed: f32) {
        self.sim.blows.push(voxel_scene::Blow {
            point,
            direction,
            impulse,
            speed,
        });
    }

    /// Carves a hole out of the voxel bodies at a point of the world, as an
    /// explosion or a tool does: in the next physics step every voxel body
    /// the hole reaches loses a ragged ball of cells about `point`.
    ///
    /// Materials are removed by how hard they are
    /// ([`voxel_grid::material_hardness`]): the softest class within
    /// `soft_radius` metres of the point, the middle class within
    /// `medium_radius` and the hard class within `hard_radius`; the hardest
    /// class and every material of infinite strength stay. The soft radius is
    /// at most [`voxel_grid::MAXIMUM_HOLE_RADIUS`], and each harder radius at
    /// most the one before it. The cells at the rim of what a radius removes
    /// are pulverised; the rest come away as chunks, cracked apart along a
    /// few planes, that keep the motion of the body they were cut from. What
    /// the hole cuts loose from the rest of a body becomes a body of its own.
    /// Nothing has to touch the bodies, no impulse is applied, and a point in
    /// the air does nothing.
    pub fn make_hole(
        &mut self,
        point: Vec3,
        soft_radius: f32,
        medium_radius: f32,
        hard_radius: f32,
    ) {
        self.sim.holes.push(voxel_scene::Hole {
            point,
            soft_radius,
            medium_radius,
            hard_radius,
        });
    }

    /// The counters of the latest destruction pass.
    pub const fn destruction_stats(&self) -> &DestructionStats {
        &self.sim.stats
    }

    /// The splits the latest destruction pass made.
    pub fn voxel_body_splits(&self) -> &[Split] {
        &self.sim.splits
    }

    /// The voxels the latest destruction pass broke off.
    pub fn voxel_breaks(&self) -> &[Break] {
        &self.sim.breaks
    }
}
