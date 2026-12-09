//! Voxel bodies: a voxel grid with the physics body that moves it, created,
//! looked up, converted and destroyed together.

use voxel_grid::Grid;
use voxel_math::{Transform, Vec3};
use voxel_physics::shape::Cuboid;
use voxel_scene::{Body, BodyKind, ComponentKind, Config, Motion};
use voxel_slot::Handle;

use crate::destruction::replace_shapes;
use crate::error::StageError;
use crate::physics::{plain_rigid, plain_static};
use crate::records::{GridEntry, VoxelBodyConfig};
use crate::stage::Stage;

/// The angular damping a dynamic voxel body starts with, each second: it
/// leaves 0.996 of a body's spin after a step of a sixtieth of a second, so
/// that debris tumbles to a stop instead of spinning on. A game sets another
/// with `Rigid::set_angular_damp`.
pub const VOXEL_BODY_ANGULAR_DAMP: f32 = 0.24;

impl Stage {
    /// Creates the physics body of a voxel body of a kind, at a pose, and
    /// returns its rigid and static handles, of which one is invalid. A rigid
    /// body gets [`VOXEL_BODY_ANGULAR_DAMP`].
    pub(crate) fn new_physics_body(
        &mut self,
        kind: BodyKind,
        transform: &Transform,
        motion: &Motion,
        grid: Handle,
    ) -> (Handle, Handle) {
        if kind == BodyKind::Dynamic {
            let handle = self.sim.world.create_rigid_body();
            let body = self.sim.world.rigid_body_mut(handle);
            body.set_transform(transform);
            body.set_linear_velocity(motion.linear);
            body.set_angular_velocity(motion.angular);
            body.set_angular_damp(VOXEL_BODY_ANGULAR_DAMP);
            body.set_voxel_grid(grid);
            return (plain_rigid(handle), Handle::default());
        }
        let handle = self.sim.world.create_static_body();
        let body = self.sim.world.static_body_mut(handle);
        body.set_transform(transform);
        body.set_kinematic(kind == BodyKind::Kinematic);
        (Handle::default(), plain_static(handle))
    }

    /// Stores the physics body of a voxel body as the entity's rigid or static
    /// body, clearing the other.
    pub(crate) fn attach_body_slot(&mut self, entity: Handle, body: &Body) {
        if body.rigid.is_valid() {
            self.components
                .set(entity, ComponentKind::RigidBody, body.rigid);
            self.components
                .set(entity, ComponentKind::StaticBody, Handle::default());
        } else {
            self.components
                .set(entity, ComponentKind::StaticBody, body.fixed);
            self.components
                .set(entity, ComponentKind::RigidBody, Handle::default());
        }
    }

    /// Fails unless an entity is live and has no voxel body, voxel grid,
    /// rigid body or static body, the slots a voxel body takes.
    pub(crate) fn require_voxel_body_slots(&self, entity: Handle) -> Result<(), StageError> {
        self.require_free(entity, ComponentKind::VoxelBody, "a voxel body")?;
        self.require_free(entity, ComponentKind::VoxelGrid, "a voxel grid")?;
        self.require_free_physics_body(entity)
    }

    /// Creates a voxel body and its grid on an entity, with a physics body of
    /// the kind the configuration names.
    ///
    /// # Errors
    ///
    /// When the entity is not live or has a voxel body, grid, rigid body or
    /// static body, or the extent is outside what a grid holds.
    pub fn create_voxel_body(
        &mut self,
        entity: Handle,
        config: VoxelBodyConfig,
    ) -> Result<Handle, StageError> {
        self.require_voxel_body_slots(entity)?;
        let grid = self.default_grid(config.dims)?;
        Ok(self.insert_voxel_body(entity, config, GridEntry::new(grid), None))
    }

    /// Makes a grid the grid of a new voxel body on an entity whose slots are
    /// free, with a physics body of the kind the configuration names, at the
    /// entity's pose. `prebuilt` is the collision shape of the grid when it
    /// was built ahead, none inside when no voxel is solid: the physics body
    /// gets it now and the next step has no collider to build. Without it the
    /// next step builds the collider from the grid.
    pub(crate) fn insert_voxel_body(
        &mut self,
        entity: Handle,
        config: VoxelBodyConfig,
        mut entry: GridEntry,
        prebuilt: Option<Option<Cuboid>>,
    ) -> Handle {
        let transform = self.entity_global_transform(entity);
        entry.grid.set_transform(&transform);
        let version = entry.grid.version();
        let grid = self.insert_grid(entry);
        self.register(entity, ComponentKind::VoxelGrid, grid);
        let (rigid, fixed) =
            self.new_physics_body(config.kind, &transform, &Motion::default(), grid);
        if rigid.is_valid() {
            self.register(entity, ComponentKind::RigidBody, rigid);
        } else {
            self.register(entity, ComponentKind::StaticBody, fixed);
        }
        let mut state = Body {
            grid,
            rigid,
            fixed,
            kind: config.kind,
            anchor_below: config.anchor_below,
            anchor_sides: config.anchor_sides,
            collider_version: 0,
            created_step: self.sim.table.physics_step(),
            fragment: false,
            source: Handle::default(),
        };
        if let Some(shape) = prebuilt
            && replace_shapes(&mut self.sim.world, &state, shape.as_ref(), false).is_ok()
        {
            state.collider_version = version;
        }
        let handle = self.sim.table.insert(state);
        self.register(entity, ComponentKind::VoxelBody, handle);
        self.attach_body_slot(entity, &state);
        self.refresh_component_active(entity);
        handle
    }

    /// Creates a voxel body on a new entity at a pose.
    ///
    /// # Errors
    ///
    /// When the extent is outside what a grid holds.
    pub fn create_voxel_body_at(
        &mut self,
        config: VoxelBodyConfig,
        transform: Transform,
    ) -> Result<Handle, StageError> {
        let name = format!("VoxelBody{}", self.components.next_name());
        let entity = self.create_entity(Config {
            name,
            transform,
            parent: Handle::default(),
            active: true,
        })?;
        self.create_voxel_body(entity, config)
    }

    /// A voxel body.
    pub fn voxel_body(&self, handle: Handle) -> Option<&Body> {
        self.sim.table.get(handle)
    }

    /// Whether a handle names a live voxel body.
    pub fn has_voxel_body(&self, handle: Handle) -> bool {
        self.sim.table.contains(handle)
    }

    /// The entity of a voxel body; invalid when it has none.
    pub fn voxel_body_entity(&self, handle: Handle) -> Handle {
        self.live_owner(self.components.owner(ComponentKind::VoxelBody, handle))
    }

    /// The voxel body of an entity.
    pub fn find_voxel_body(&self, entity: Handle) -> Option<Handle> {
        self.find(entity, ComponentKind::VoxelBody)
    }

    /// The voxel bodies.
    pub fn voxel_bodies(&self) -> &[Handle] {
        self.sim.table.handles()
    }

    /// The grid of a voxel body.
    pub fn voxel_body_grid(&self, body: Handle) -> Option<Handle> {
        self.sim.table.get(body).map(|value| value.grid)
    }

    /// How a voxel body moves.
    pub fn voxel_body_kind(&self, body: Handle) -> Option<BodyKind> {
        self.sim.table.get(body).map(|value| value.kind)
    }

    /// The rigid body of a dynamic voxel body.
    pub fn voxel_body_rigid_body(&self, body: Handle) -> Option<Handle> {
        self.sim
            .table
            .get(body)
            .map(|value| value.rigid)
            .filter(|handle| handle.is_valid())
    }

    /// The static body of a static or kinematic voxel body.
    pub fn voxel_body_static_body(&self, body: Handle) -> Option<Handle> {
        self.sim
            .table
            .get(body)
            .map(|value| value.fixed)
            .filter(|handle| handle.is_valid())
    }

    /// Destroys a voxel body with its grid and physics body.
    pub fn destroy_voxel_body(&mut self, handle: Handle) {
        let Some(state) = self.sim.table.get(handle).copied() else {
            return;
        };
        let owner = self.components.owner(ComponentKind::VoxelBody, handle);
        self.remove_body_parts(owner, handle, &state);
    }

    /// Destroys the grid and physics body of a voxel body, drops its record and
    /// logs the removal of every component it had.
    pub(crate) fn remove_body_parts(&mut self, owner: Handle, handle: Handle, state: &Body) {
        if state.rigid.is_valid() {
            self.components.clear_pose(state.rigid);
            self.remove_rigid_body(state.rigid);
            self.components
                .clear_owner(ComponentKind::RigidBody, state.rigid);
        }
        if state.fixed.is_valid() {
            self.remove_static_body(state.fixed);
            self.components
                .clear_owner(ComponentKind::StaticBody, state.fixed);
        }
        self.grids.remove(state.grid);
        self.components
            .clear_owner(ComponentKind::VoxelGrid, state.grid);
        self.sim.table.remove(handle);
        self.components
            .clear_owner(ComponentKind::VoxelBody, handle);
        if self.components.get(owner, ComponentKind::VoxelBody) == Some(handle) {
            for kind in [
                ComponentKind::VoxelBody,
                ComponentKind::VoxelGrid,
                ComponentKind::RigidBody,
                ComponentKind::StaticBody,
            ] {
                self.components.set(owner, kind, Handle::default());
            }
        }
        self.record_removed(owner, ComponentKind::VoxelBody, handle);
        if state.rigid.is_valid() {
            self.record_removed(owner, ComponentKind::RigidBody, state.rigid);
        }
        if state.fixed.is_valid() {
            self.record_removed(owner, ComponentKind::StaticBody, state.fixed);
        }
        self.record_removed(owner, ComponentKind::VoxelGrid, state.grid);
    }

    /// Removes a grid, unlinking the rigid bodies that move it, unless it is the
    /// grid of a voxel body, which is destroyed whole instead. Returns whether
    /// the grid itself was removed.
    pub(crate) fn destroy_grid_component(&mut self, handle: Handle) -> bool {
        let owner = self.components.owner(ComponentKind::VoxelGrid, handle);
        if let Some(body) = self.find(owner, ComponentKind::VoxelBody)
            && self
                .sim
                .table
                .get(body)
                .is_some_and(|value| value.grid == handle)
        {
            self.destroy_voxel_body(body);
            return false;
        }
        self.grids.remove(handle);
        let rigid_bodies = self.sim.world.rigid_bodies().to_vec();
        for body in rigid_bodies {
            if self.sim.world.rigid_body(body).voxel_grid() == handle {
                self.sim
                    .world
                    .rigid_body_mut(body)
                    .set_voxel_grid(Handle::default());
            }
        }
        true
    }

    /// Turns the voxel grid of an entity into the grid of a voxel body,
    /// keeping its voxels and palette. `anchor_below` and `anchor_sides` are
    /// those of [`VoxelBodyConfig`].
    ///
    /// # Errors
    ///
    /// When the entity is not live or the grid cannot be rebuilt.
    pub fn attach_voxel_body(
        &mut self,
        entity: Handle,
        kind: BodyKind,
        anchor_below: i32,
        anchor_sides: bool,
    ) -> Result<(), StageError> {
        if self.find_voxel_body(entity).is_some() {
            return Ok(());
        }
        let existing = self
            .find_voxel_grid(entity)
            .ok_or_else(|| StageError::new("Entity has no voxel grid"))?;
        let source = self
            .voxel_grid(existing)
            .cloned()
            .ok_or_else(|| StageError::new("Entity has no voxel grid"))?;
        self.destroy_component(ComponentKind::VoxelGrid, existing);
        let body = self.create_voxel_body(
            entity,
            VoxelBodyConfig {
                dims: source.dims(),
                kind,
                anchor_below,
                anchor_sides,
            },
        )?;
        let grid = self
            .voxel_body_grid(body)
            .and_then(|handle| self.voxel_grid_mut(handle))
            .ok_or_else(|| StageError::new("Voxel body has no grid"))?;
        grid.set_palette(source.palette())
            .map_err(|error| StageError::new(format!("{error:?}")))?;
        grid.set_cells(source.cells())
            .map_err(|error| StageError::new(format!("{error:?}")))
    }

    /// Turns the voxel body of an entity back into a plain voxel grid, keeping
    /// its voxels and palette.
    ///
    /// # Errors
    ///
    /// When the grid cannot be rebuilt.
    pub fn detach_voxel_body(&mut self, entity: Handle) -> Result<(), StageError> {
        let Some(body) = self.find_voxel_body(entity) else {
            return Ok(());
        };
        let source = self
            .voxel_body_grid(body)
            .and_then(|handle| self.voxel_grid(handle))
            .cloned()
            .ok_or_else(|| StageError::new("Voxel body has no grid"))?;
        self.destroy_component(ComponentKind::VoxelBody, body);
        let mut grid = Grid::new(source.dims(), Vec3::ZERO, source.palette())
            .map_err(|error| StageError::new(format!("{error:?}")))?;
        grid.set_cells(source.cells())
            .map_err(|error| StageError::new(format!("{error:?}")))?;
        self.create_voxel_grid(entity, grid)?;
        Ok(())
    }
}
