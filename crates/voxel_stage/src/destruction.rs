//! The stage as the host of the voxel body table's physics step: every effect
//! of the destruction pass that touches a grid, a physics body, an entity or
//! the change log is performed here.

use std::collections::BTreeMap;
use std::sync::Arc;

use voxel_grid::{Damage, Fracture, Spread, each_mut};
use voxel_math::{Basis, Transform, Vec3};
use voxel_physics::World;
use voxel_physics::material::Material;
use voxel_physics::shape::Cuboid;
use voxel_physics::voxels::{PALETTE_SIZE, VoxelCollision};
use voxel_scene::{
    Analysis, BodiesHost, Body, BodyKind, Carve, Collider, Component, ComponentKind, Config,
    FailedCell, GridView, Group, Impact, ImpactParams, Motion, Piece, Pose, Replaced,
    Settings as DestructionSettings, ShapeRef, Split, Summary,
};
use voxel_slot::Handle;

use crate::analysis::{Analyst, Colliders, Job, Tables};
use crate::changes::ChangeKind;
use crate::physics::{plain_rigid, plain_static, rigid_of, static_of};
use crate::records::GridEntry;
use crate::stage::Stage;

/// Bodies from which the collision data of new pieces is built side by side
/// on the worker threads: fewer are done before the threads have woken.
const SIDE_BY_SIDE: usize = 8;

/// Most boxes of changed cells the colliders of a body are brought up to
/// date with.
const COLLIDER_BOXES: usize = 64;

/// Kilograms a debris body has to stop at a touching point, the impulse over
/// the closing speed, for the impact to count although it is debris.
const CAUGHT_KILOGRAMS: f32 = 100.0;

/// The share of the force a body pressed on a structure with that is kept
/// from one step to the next: the force of a touching point jumps from step
/// to step.
const LOAD_KEPT: f32 = 0.8;

/// Metres a second above which a body is not taken to rest on a structure.
const LOAD_SPEED: f32 = 0.5;

/// How many times its weight a body is taken to press on a structure with
/// at most.
const LOAD_WEIGHT: f32 = 1.0;

/// Newtons below which the force of a body that no longer touches a
/// structure is forgotten.
const LOAD_LEAST: f32 = 50.0;

/// The share of the forces a structure was worked on with that what rests
/// on it has to change by, beside [`LOAD_SLACK`], for it to be worked on
/// again.
const LOAD_SHARE: f32 = 0.2;

/// Newtons what rests on a structure has to change by, beside
/// [`LOAD_SHARE`], for it to be worked on again: the weight of two tonnes.
const LOAD_SLACK: f32 = 20_000.0;

/// Metres along a side of the patches of a structure that what a body
/// presses on it with is gathered in: a slab that lies on a floor loads the
/// floor where it touches it and not at one point.
const LOAD_PATCH: f32 = 0.8;

/// The patch of [`LOAD_PATCH`] a point of the frame of a structure lies in.
fn patch_of(at: Vec3) -> [i32; 3] {
    [at.x, at.y, at.z].map(|along| (along / LOAD_PATCH).floor() as i32)
}

/// Where a body presses on a noted body: the place of the noted body among
/// those noted, the index and generation of the rigid body, and the patch.
type Pressing = (usize, u32, u32, [i32; 3]);

/// What a body presses on a patch with in a step: the force, the points it
/// touches at, each times its impulse, and the sum of the impulses.
type Pressed = (Vec3, Vec3, f32);

/// The worker threads of the physics world, as what the destruction of a
/// grid spreads its jobs over.
struct Threads<'a>(voxel_physics::world::Workers<'a>);

impl Spread for Threads<'_> {
    /// Runs the jobs on the worker threads and the calling one.
    fn each(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        self.0.each(count, job);
    }
}

/// Borrows a stage for the length of one physics step.
pub(crate) struct StageHost<'a> {
    /// The stage that is stepped.
    stage: &'a mut Stage,
}

impl<'a> StageHost<'a> {
    /// Borrows a stage as a host.
    pub(crate) const fn new(stage: &'a mut Stage) -> Self {
        Self { stage }
    }

    /// The fracture the latest analysis kept.
    fn kept(&self) -> Result<&Fracture, voxel_scene::Failure> {
        self.stage
            .sim
            .fracture
            .as_ref()
            .ok_or_else(|| failure("no fracture is kept"))
    }

    /// The grid and the stress field of a slot, which is made for the grid
    /// when the slot is the next one.
    ///
    /// # Errors
    ///
    /// When the grid is gone or the slot is neither a field nor the next one.
    fn field(
        &mut self,
        slot: u32,
        grid: Handle,
    ) -> Result<(&voxel_grid::Grid, &mut Damage), voxel_scene::Failure> {
        let Some(entry) = self.stage.grids.get(grid) else {
            return Err(failure("the grid of the body is gone"));
        };
        let damages = &mut self.stage.sim.damages;
        if slot as usize == damages.len() {
            damages.push(Damage::new(&entry.grid));
        }
        let Some(damage) = damages.get_mut(slot as usize) else {
            return Err(failure("the stress field is missing"));
        };
        Ok((&entry.grid, damage))
    }

    /// Hands the structure kept with a grid to the thread that works on
    /// structures, with a picture of the grid as it is now, and returns the
    /// number to collect it under; none when the grid keeps no structure.
    fn send_structure(&mut self, grid: Handle) -> Option<u64> {
        let sim = &mut self.stage.sim;
        let entry = self.stage.grids.get_mut(grid)?;
        let structure = entry.structure.take()?;
        let ticket = sim.next_ticket;
        sim.next_ticket += 1;
        sim.tickets.push((ticket, grid));
        sim.structurer
            .get_or_insert_with(crate::structure::Structurer::new)
            .start(crate::structure::Task {
                ticket,
                grid: entry.grid.clone(),
                structure,
            });
        Some(ticket)
    }
}

/// A failure of the step with a description.
fn failure(message: &str) -> voxel_scene::Failure {
    voxel_scene::Failure {
        message: Some(message.to_owned()),
    }
}

/// The group of the grid crate a group of the scene crate names.
const fn grid_group(group: Group) -> voxel_grid::Group {
    match group {
        Group::Solid => voxel_grid::Group::Solid,
        Group::Failed => voxel_grid::Group::Failed,
    }
}

/// The reference of a shape as the scene crate names it.
const fn shape_ref(shape: voxel_physics::shape::Ref) -> ShapeRef {
    ShapeRef {
        rigid: plain_rigid(shape.rigid),
        fixed: plain_static(shape.fixed),
        shape: shape.shape,
    }
}

/// The coordinate as an array.
const fn coordinate(coord: voxel_grid::Coord) -> [u32; 3] {
    [coord.x, coord.y, coord.z]
}

/// Which palette ids are solid and the physics material of each id, as the
/// physics world takes them.
fn collider_tables(collider: &Collider) -> ([bool; PALETTE_SIZE], Vec<Material>) {
    let materials: Vec<Material> = collider
        .materials
        .iter()
        .map(|material| Material {
            density: material.density,
            friction: material.friction,
            restitution: material.restitution,
            rolling_resistance: material.rolling_resistance,
        })
        .collect();
    let mut physical = [false; PALETTE_SIZE];
    for (flag, &solid) in physical.iter_mut().zip(&collider.physical) {
        *flag = solid;
    }
    (physical, materials)
}

/// The voxel shape of collision data, or nothing when no cell is solid.
fn shape_of(voxels: VoxelCollision) -> Option<Cuboid> {
    if voxels.solid_count() == 0 {
        return None;
    }
    let center = voxels.half_extents();
    Some(Cuboid::from_voxels(
        Arc::new(voxels),
        Transform::new(Basis::IDENTITY, center),
    ))
}

/// The voxel shape a collider describes, or nothing when no cell is solid.
/// It reads nothing but the collider, so it may be built on any thread.
pub(crate) fn voxel_shape(collider: Collider) -> Option<Cuboid> {
    let (physical, materials) = collider_tables(&collider);
    shape_of(VoxelCollision::new(
        collider.dims,
        collider.size,
        collider.ids,
        &physical,
        &materials,
    ))
}

/// The collision data of the voxel shape a voxel body has in the physics
/// world, when it has exactly one shape and that is a voxel shape.
fn current_voxels(world: &World, body: &Body) -> Option<Arc<VoxelCollision>> {
    let shapes = if body.kind == BodyKind::Dynamic {
        world.find_rigid_body(rigid_of(body.rigid))?.boxes()
    } else {
        world.find_static_body(static_of(body.fixed))?.boxes()
    };
    match shapes {
        [only] => only.voxels.clone(),
        _ => None,
    }
}

/// Replaces the shapes of the physics body of a voxel body with a voxel
/// shape, or with none, as every collider rebuild does. `debris` marks a
/// rigid body as debris.
///
/// # Errors
///
/// When the physics body of the voxel body is gone.
pub(crate) fn replace_shapes(
    world: &mut World,
    body: &Body,
    shape: Option<&Cuboid>,
    debris: bool,
) -> Result<(), voxel_scene::Failure> {
    if body.kind == BodyKind::Dynamic {
        let handle = rigid_of(body.rigid);
        if !world.has_rigid_body(handle) {
            return Err(failure("the voxel body has no rigid body"));
        }
        let rigid = world.rigid_body_mut(handle);
        rigid.clear_shapes();
        if let Some(shape) = shape {
            rigid.add_box(shape);
        }
        rigid.set_debris(debris);
        return Ok(());
    }
    let handle = static_of(body.fixed);
    if !world.has_static_body(handle) {
        return Err(failure("the voxel body has no static body"));
    }
    let fixed = world.static_body_mut(handle);
    fixed.clear_shapes();
    if let Some(shape) = shape {
        fixed.add_box(shape);
    }
    Ok(())
}

/// Whether a rebuild of the colliders of a body patches the collision data
/// the body has: the collider names the cells that changed, and the body has
/// the collision data of a grid of the same extent.
fn patches(world: &World, body: &Body, collider: &Collider) -> bool {
    !collider.changed.is_empty()
        && current_voxels(world, body)
            .is_some_and(|old| old.dims() == collider.dims && old.size() == collider.size)
}

/// Replaces the shapes of the physics body of a voxel body.
///
/// When the collider names the cells that changed and the body has the
/// collision data of the same grid, that data is patched around those
/// cells, which gives the same shape as building it from nothing for the
/// cost of the cells that changed. A static or kinematic body is patched
/// in place, so it keeps its contacts and only what lies near the changed
/// cells is looked at again; the data of a rigid body is taken from it,
/// patched and given back as a new shape, since its mass changes with it.
///
/// # Errors
///
/// When the grid or the physics body of the voxel body is gone.
fn set_collider(
    stage: &mut Stage,
    body: &Body,
    mut collider: Collider,
    debris: bool,
) -> Result<(), voxel_scene::Failure> {
    let world = &mut stage.sim.world;
    let Some(entry) = stage.grids.get(body.grid) else {
        return Err(failure("the grid of the body is gone"));
    };
    let cells = entry.grid.cells();
    let before = current_voxels(world, body).filter(|_| patches(world, body, &collider));
    let shape = match before {
        Some(old) if body.kind != BodyKind::Dynamic => {
            drop(old);
            let (physical, materials) = collider_tables(&collider);
            let mut solid = 0;
            let patched = world.static_body_mut(static_of(body.fixed)).patch_voxels(
                0,
                &collider.changed,
                |voxels| {
                    voxels.patch(cells, &physical, &materials, &collider.changed);
                    solid = voxels.solid_count();
                },
            );
            if patched.is_ok() && solid > 0 {
                return Ok(());
            }
            if patched.is_ok() {
                return replace_shapes(world, body, None, debris);
            }
            collider.ids = cells.to_vec();
            voxel_shape(collider)
        }
        Some(old) => {
            replace_shapes(world, body, None, debris)?;
            let mut voxels = Arc::try_unwrap(old).unwrap_or_else(|shared| (*shared).clone());
            let (physical, materials) = collider_tables(&collider);
            voxels.patch(cells, &physical, &materials, &collider.changed);
            shape_of(voxels)
        }
        None => {
            if collider.ids.len() != cells.len() {
                collider.ids = cells.to_vec();
            }
            voxel_shape(collider)
        }
    };
    replace_shapes(world, body, shape.as_ref(), debris)
}

/// Hands the physics body of a voxel body collision data that was worked out
/// ahead for the grid as it is. A static or kinematic body that has the data
/// of the same grid has it replaced in place, as a patch of it would leave
/// it, and what it had is kept for the analysis thread to free; any other
/// body gets a new shape.
///
/// # Errors
///
/// When the physics body of the voxel body is gone.
fn set_prepared(
    stage: &mut Stage,
    body: &Body,
    voxels: Arc<VoxelCollision>,
    collider: &Collider,
    debris: bool,
) -> Result<(), voxel_scene::Failure> {
    let world = &mut stage.sim.world;
    if voxels.solid_count() == 0 {
        return replace_shapes(world, body, None, debris);
    }
    if body.kind != BodyKind::Dynamic && patches(world, body, collider) {
        let replaced = world.static_body_mut(static_of(body.fixed)).replace_voxels(
            0,
            Arc::clone(&voxels),
            &collider.changed,
        );
        if let Ok(before) = replaced {
            if let Some(analyst) = &stage.sim.analyst {
                analyst.give_back(before, &voxels);
            }
            return Ok(());
        }
    }
    let center = voxels.half_extents();
    let shape = Cuboid::from_voxels(voxels, Transform::new(Basis::IDENTITY, center));
    replace_shapes(world, body, Some(&shape), debris)
}

/// The collision data of a body that is built from nothing, to be built
/// beside that of the others.
struct Fresh<'a> {
    /// The place of the body among the bodies of the rebuild.
    place: usize,
    /// The collider, until the shape is built from it.
    collider: Option<Collider>,
    /// The cells of the grid of the body.
    cells: &'a [u8],
    /// Whether the body is dynamic, and its shape is weighed.
    dynamic: bool,
    /// The voxel shape, once built; none inside when no cell is solid.
    shape: Option<Option<Cuboid>>,
}

impl Fresh<'_> {
    /// Builds the voxel shape, and weighs it for a dynamic body, so that
    /// neither is left for the thread that hands the shape to the body.
    fn build(&mut self) {
        let Some(mut collider) = self.collider.take() else {
            return;
        };
        if collider.ids.len() != self.cells.len() {
            collider.ids = self.cells.to_vec();
        }
        let shape = voxel_shape(collider);
        if self.dynamic
            && let Some(voxels) = shape.as_ref().and_then(|shape| shape.voxels.as_ref())
        {
            voxels.mass();
        }
        self.shape = Some(shape);
    }
}

impl BodiesHost for StageHost<'_> {
    /// Resolves the transforms the entities wait to have written.
    fn resolve_transforms(&mut self) {
        self.stage.resolve_transforms();
    }

    /// Steps the physics world.
    fn step_physics(&mut self) -> Result<(), voxel_scene::Failure> {
        self.stage.sim.world.step();
        Ok(())
    }

    /// Writes the poses of the simulated bodies to their entities.
    fn apply_body_transforms(&mut self) -> Result<(), voxel_scene::Failure> {
        self.stage.apply_body_transforms();
        Ok(())
    }

    /// Re-establishes the owner and component handles of a body.
    fn sync_owner(&mut self, handle: Handle, body: &Body) {
        let stage = &mut *self.stage;
        let owner = stage.components.owner(ComponentKind::VoxelBody, handle);
        if body.rigid.is_valid() {
            stage
                .components
                .set_owner(ComponentKind::RigidBody, body.rigid, owner);
        }
        if body.fixed.is_valid() {
            stage
                .components
                .set_owner(ComponentKind::StaticBody, body.fixed, owner);
        }
        if stage.components.is_tracked(owner) {
            stage
                .components
                .set(owner, ComponentKind::VoxelBody, handle);
            stage
                .components
                .set(owner, ComponentKind::VoxelGrid, body.grid);
            stage.attach_body_slot(owner, body);
        }
    }

    /// Describes a grid.
    fn grid_view(&mut self, grid: Handle) -> Option<GridView<'_>> {
        self.stage.grids.get(grid).map(|entry| GridView {
            dims: entry.grid.dims(),
            version: entry.grid.version(),
            cells: entry.grid.cells(),
            palette: entry.grid.palette(),
        })
    }

    /// Replaces the shapes of the physics bodies of voxel bodies, in order.
    /// A body whose grid holds collision data worked out ahead for the
    /// version it is at is handed that data. Of the others, the shapes that
    /// are built from nothing are built side by side on the worker threads
    /// of the physics world first; the bodies whose collision data is
    /// patched are done one by one as [`set_collider`] describes.
    fn set_colliders(
        &mut self,
        bodies: Vec<(Body, Collider, bool)>,
    ) -> Result<(), (usize, voxel_scene::Failure)> {
        let mut bodies: Vec<(Body, Option<Collider>, bool)> = bodies
            .into_iter()
            .map(|(body, collider, debris)| (body, Some(collider), debris))
            .collect();
        let mut ready: Vec<Option<Option<Cuboid>>> = bodies.iter().map(|_| None).collect();
        let prepared: Vec<Option<Arc<VoxelCollision>>> = bodies
            .iter()
            .map(|(body, _, _)| {
                let entry = self.stage.grids.get_mut(body.grid)?;
                let (version, voxels) = entry.collision.take()?;
                (version == entry.grid.version()).then_some(voxels)
            })
            .collect();
        {
            let stage = &*self.stage;
            let world = &stage.sim.world;
            let mut fresh: Vec<Fresh<'_>> = bodies
                .iter_mut()
                .enumerate()
                .filter_map(|(place, (body, collider, _))| {
                    let entry = stage.grids.get(body.grid)?;
                    if prepared[place].is_some()
                        || collider
                            .as_ref()
                            .is_none_or(|collider| patches(world, body, collider))
                    {
                        return None;
                    }
                    Some(Fresh {
                        place,
                        collider: collider.take(),
                        cells: entry.grid.cells(),
                        dynamic: body.kind == BodyKind::Dynamic,
                        shape: None,
                    })
                })
                .collect();
            if fresh.len() < SIDE_BY_SIDE {
                fresh.iter_mut().for_each(Fresh::build);
            } else {
                each_mut(&Threads(world.workers()), &mut fresh, |_, job| job.build());
            }
            for job in fresh {
                ready[job.place] = job.shape;
            }
        }
        for (place, (((body, collider, debris), shape), ahead)) in
            bodies.into_iter().zip(ready).zip(prepared).enumerate()
        {
            let done = match (ahead, shape, collider) {
                (Some(voxels), _, Some(collider)) => {
                    set_prepared(self.stage, &body, voxels, &collider, debris)
                }
                (_, Some(shape), _) => {
                    replace_shapes(&mut self.stage.sim.world, &body, shape.as_ref(), debris)
                }
                (_, None, Some(collider)) => set_collider(self.stage, &body, collider, debris),
                (_, None, None) => Ok(()),
            };
            done.map_err(|failure| (place, failure))?;
        }
        Ok(())
    }

    /// The destruction settings.
    fn settings(&mut self) -> DestructionSettings {
        self.stage.sim.settings
    }

    /// The impacts of the step that just ran that close fast enough. An
    /// impact of a debris body is left out: a crumb neither
    /// breaks what it strikes nor breaks further itself, so the rubble of a
    /// blast does not stress the building it rains on cell by cell, a
    /// thousand impacts a step. A crumb that stops at least
    /// [`CAUGHT_KILOGRAMS`], its impulse over its closing speed, is caught
    /// under something heavy, and that impact is kept: the weight behind it
    /// is what lands.
    fn impacts(&mut self, minimum_closing_speed: f32) -> Vec<Impact> {
        let world = &self.stage.sim.world;
        let debris = |shape: voxel_physics::shape::Ref| {
            !shape.is_static()
                && world
                    .find_rigid_body(shape.rigid)
                    .is_some_and(voxel_physics::body::Rigid::debris)
        };
        world
            .impacts()
            .iter()
            .filter(|impact| {
                impact.closing_speed >= minimum_closing_speed
                    && (impact.impulse >= CAUGHT_KILOGRAMS * impact.closing_speed
                        || (!debris(impact.shape_a) && !debris(impact.shape_b)))
            })
            .map(|impact| Impact {
                shape_a: shape_ref(impact.shape_a),
                shape_b: shape_ref(impact.shape_b),
                point: impact.point,
                normal: impact.normal,
                closing_speed: impact.closing_speed,
                impulse: impact.impulse,
            })
            .collect()
    }

    /// Takes the blows struck since the last pass.
    fn take_blows(&mut self) -> Vec<voxel_scene::Blow> {
        std::mem::take(&mut self.stage.sim.blows)
    }

    /// Takes the holes carved since the last pass.
    fn take_holes(&mut self) -> Vec<voxel_scene::Hole> {
        std::mem::take(&mut self.stage.sim.holes)
    }

    /// The revision of the links between entities and components.
    fn link_revision(&mut self) -> u64 {
        self.stage.components.links()
    }

    /// Moves the grids whose cells may have changed to `grids`.
    fn take_edited_grids(&mut self, grids: &mut Vec<Handle>) {
        self.stage.sim.edited_grids.drain_into(grids);
    }

    /// The boxes of the cells of a grid written since a version, when known,
    /// [`COLLIDER_BOXES`] of them at most: the physics world looks around
    /// every box for what rested there, so the many small boxes a grid tells
    /// a hole apart into are joined into a few.
    fn cells_changed_since(&mut self, grid: Handle, version: u64) -> Vec<([u32; 3], [u32; 3])> {
        self.stage.grids.get(grid).map_or_else(Vec::new, |entry| {
            voxel_grid::fewer_boxes(&entry.grid.cells_changed_since(version), COLLIDER_BOXES)
                .iter()
                .map(|cells| (coordinate(cells.min), coordinate(cells.max)))
                .collect()
        })
    }

    /// The length of a physics step.
    fn fixed_step_seconds(&mut self) -> f32 {
        self.stage.sim.world.settings().fixed_step_seconds
    }

    /// The pose and velocities of the physics body of a voxel body.
    fn pose(&mut self, body: &Body) -> Pose {
        let world = &self.stage.sim.world;
        if body.kind == BodyKind::Dynamic {
            return world.find_rigid_body(rigid_of(body.rigid)).map_or_else(
                identity_pose,
                |rigid| Pose {
                    transform: *rigid.transform(),
                    motion: Motion {
                        linear: rigid.linear_velocity(),
                        angular: rigid.angular_velocity(),
                    },
                },
            );
        }
        world
            .find_static_body(static_of(body.fixed))
            .map_or_else(identity_pose, |fixed| {
                let motion = if body.kind == BodyKind::Kinematic {
                    Motion {
                        linear: fixed.linear_velocity(),
                        angular: fixed.angular_velocity(),
                    }
                } else {
                    Motion::default()
                };
                Pose {
                    transform: *fixed.transform(),
                    motion,
                }
            })
    }

    /// Starts a destruction pass. What the fractures being worked out find
    /// is kept for the passes that collect them.
    fn begin_pass(&mut self) {
        let sim = &mut self.stage.sim;
        sim.splits.clear();
        sim.damages.clear();
        sim.carves.clear();
        sim.crushes.clear();
        sim.fracture = None;
        sim.last_piece_grid = Handle::default();
    }

    /// Ends a destruction pass.
    fn end_pass(&mut self) {
        self.stage.sim.fracture = None;
    }

    /// Adds an impact to the stress field of a grid.
    fn add_damage(
        &mut self,
        slot: u32,
        grid: Handle,
        pose: &Transform,
        point: Vec3,
        impulse: f32,
        params: &ImpactParams,
    ) -> Result<(), voxel_scene::Failure> {
        let (grid, damage) = self.field(slot, grid)?;
        damage.add_impact(
            grid,
            pose,
            point,
            impulse,
            &voxel_grid::ImpactParams {
                radius: params.radius,
                falloff_radius: params.falloff_radius,
                fixed_step_seconds: params.fixed_step_seconds,
            },
        );
        Ok(())
    }

    /// Notes the holes to carve out of the grids of their stress fields; the
    /// thread that works the fractures out carves them.
    fn add_holes(
        &mut self,
        carves: &[Carve],
        holes: &[voxel_scene::Hole],
    ) -> Result<(), voxel_scene::Failure> {
        for carve in carves {
            self.field(carve.slot, carve.grid)?;
            let Some(hole) = holes.get(carve.hole as usize) else {
                continue;
            };
            let noted = &mut self.stage.sim.carves;
            let slot = carve.slot as usize;
            if noted.len() <= slot {
                noted.resize_with(slot + 1, Vec::new);
            }
            noted[slot].push((
                carve.pose,
                voxel_grid::Hole {
                    point: hole.point,
                    soft_radius: hole.soft_radius,
                    medium_radius: hole.medium_radius,
                    hard_radius: hole.hard_radius,
                },
            ));
        }
        Ok(())
    }

    /// Notes a crush of the grid of a stress field; the thread that works
    /// the fractures out crushes the cells.
    fn add_crush(
        &mut self,
        slot: u32,
        grid: Handle,
        pose: &Transform,
        crush: &voxel_scene::Crush,
    ) -> Result<(), voxel_scene::Failure> {
        self.field(slot, grid)?;
        let noted = &mut self.stage.sim.crushes;
        let slot = slot as usize;
        if noted.len() <= slot {
            noted.resize_with(slot + 1, Vec::new);
        }
        noted[slot].push((
            *pose,
            voxel_grid::Crush {
                point: crush.point,
                direction: crush.direction,
                energy: crush.energy,
                against: crush.against,
            },
        ));
        Ok(())
    }

    /// Makes the structure of the grid of a body, as the grid is now, under
    /// the gravity of the world as the body is turned.
    fn watch_structure(&mut self, body: &Body) {
        let turned = self.pose(body).transform.basis.transposed();
        let gravity = turned * self.stage.sim.world.gravity();
        let Some(entry) = self.stage.grids.get_mut(body.grid) else {
            return;
        };
        if entry.watched {
            return;
        }
        entry.watched = true;
        entry.cuts.clear();
        entry.structure = Some(Box::new(voxel_grid::Structure::new(
            &entry.grid,
            voxel_grid::Hold {
                below: body.anchor_below,
                sides: body.anchor_sides,
                gravity,
            },
        )));
    }

    /// Hands the structure of the grid of a body to the thread that works
    /// on structures, with a picture of the grid as it is now and with what
    /// rests on the body, when that has changed by more than a little since
    /// the structure was last worked on.
    fn start_structure(&mut self, body: &Body) -> Option<u64> {
        let changed = self.structure_load_changed(body);
        let entry = self.stage.grids.get_mut(body.grid)?;
        if changed {
            let loads: Vec<voxel_grid::Load> =
                entry.resting.iter().map(|(_, _, load)| *load).collect();
            let total = loads.iter().map(|load| load.force.length()).sum();
            entry.pressed = (loads, total);
        }
        let loads = entry.pressed.0.clone();
        entry.structure.as_mut()?.set_loads(loads);
        self.send_structure(body.grid)
    }

    /// Gathers the force every rigid body presses on each noted body with,
    /// from the touching points of the step that just ran, patch by patch
    /// of [`LOAD_PATCH`] of the frame of the noted body, and brings what
    /// rests on the noted bodies up to date with it: the force of a patch
    /// follows what is measured by [`LOAD_KEPT`] a step, stays while the
    /// body that pressed there sleeps, fades once it is awake and presses no
    /// more, and is forgotten when the body is gone. Only a body slower than
    /// [`LOAD_SPEED`] is measured, and never for more than
    /// [`LOAD_WEIGHT`] times its weight: what falls onto a structure strikes
    /// it, which is the business of the crush, and loads it once it lies.
    fn note_structure_loads(&mut self, bodies: &[Body]) {
        let poses: Vec<Transform> = bodies
            .iter()
            .map(|body| self.pose(body).transform.inverse_orthonormal())
            .collect();
        let world = &self.stage.sim.world;
        let settings = world.settings();
        let to_force = settings.substeps.max(1) as f32 / settings.fixed_step_seconds;
        let mut pressing: BTreeMap<Pressing, Pressed> = BTreeMap::new();
        for impact in world.impacts() {
            let (fixed, rigid, toward) = if impact.shape_a.is_static() {
                (impact.shape_a.fixed, impact.shape_b.rigid, -1.0)
            } else if impact.shape_b.is_static() {
                (impact.shape_b.fixed, impact.shape_a.rigid, 1.0)
            } else {
                continue;
            };
            if world
                .find_rigid_body(rigid)
                .is_none_or(|found| found.linear_velocity().length() > LOAD_SPEED)
            {
                continue;
            }
            let Some(place) = bodies
                .iter()
                .position(|body| static_of(body.fixed) == fixed)
            else {
                continue;
            };
            let at = poses[place].transform_point(impact.point);
            let force = poses[place]
                .basis
                .apply(impact.normal * (toward * impact.impulse * to_force));
            let found = pressing
                .entry((place, rigid.index, rigid.generation, patch_of(at)))
                .or_insert((Vec3::ZERO, Vec3::ZERO, 0.0));
            found.0 += force;
            found.1 += at * impact.impulse;
            found.2 += impact.impulse;
        }
        for (place, body) in bodies.iter().enumerate() {
            let world = &self.stage.sim.world;
            let Some(entry) = self.stage.grids.get_mut(body.grid) else {
                continue;
            };
            let mut measured: BTreeMap<(u32, u32), f32> = BTreeMap::new();
            for (key, found) in pressing
                .range((place, 0, 0, [i32::MIN; 3])..=(place, u32::MAX, u32::MAX, [i32::MAX; 3]))
            {
                *measured.entry((key.1, key.2)).or_insert(0.0) += found.0.length();
            }
            let pull = world.gravity().length();
            let believed = |index: u32, generation: u32| {
                let most = world
                    .find_rigid_body(voxel_physics::body::RigidHandle::new(index, generation))
                    .map_or(0.0, |found| found.mass() * pull * LOAD_WEIGHT);
                let found = measured.get(&(index, generation)).copied().unwrap_or(0.0);
                if found > most { most / found } else { 1.0 }
            };
            entry.resting.retain_mut(|(rigid, patch, load)| {
                match pressing.remove(&(place, rigid.index, rigid.generation, *patch)) {
                    Some((force, points, impulse)) => {
                        let force = force * believed(rigid.index, rigid.generation);
                        load.force = load.force * LOAD_KEPT + force * (1.0 - LOAD_KEPT);
                        if impulse > 0.0 {
                            load.at = points / impulse;
                        }
                        true
                    }
                    None => match world.find_rigid_body(*rigid) {
                        None => false,
                        Some(resting) if resting.sleeping() => true,
                        Some(_) => {
                            load.force *= LOAD_KEPT;
                            load.force.length() >= LOAD_LEAST
                        }
                    },
                }
            });
            let fresh: Vec<_> = pressing
                .range((place, 0, 0, [i32::MIN; 3])..=(place, u32::MAX, u32::MAX, [i32::MAX; 3]))
                .filter(|(_, found)| found.2 > 0.0)
                .map(|(key, found)| {
                    (
                        voxel_physics::body::RigidHandle::new(key.1, key.2),
                        key.3,
                        voxel_grid::Load {
                            at: found.1 / found.2,
                            force: found.0 * (believed(key.1, key.2) * (1.0 - LOAD_KEPT)),
                        },
                    )
                })
                .collect();
            entry.resting.extend(fresh);
        }
    }

    /// Whether the forces that rest on the grid of a body sum to more or
    /// less than those its structure was last worked on with by more than
    /// [`LOAD_SHARE`] of them and [`LOAD_SLACK`].
    fn structure_load_changed(&mut self, body: &Body) -> bool {
        self.stage.grids.get(body.grid).is_some_and(|entry| {
            let total: f32 = entry
                .resting
                .iter()
                .map(|(_, _, load)| load.force.length())
                .sum();
            (total - entry.pressed.1).abs() > entry.pressed.1 * LOAD_SHARE + LOAD_SLACK
        })
    }

    /// Makes the structure of a loose body as it lands, resting on the
    /// points it touches under its weight times what stopping it takes, or
    /// goes on with the one made before, and hands it to the thread.
    fn start_landing(&mut self, body: &Body, landing: Option<(&[Vec3], f32)>) -> Option<u64> {
        if let Some((supports, weight)) = landing {
            let turned = self.pose(body).transform.basis.transposed();
            let gravity = turned * self.stage.sim.world.gravity() * weight;
            let entry = self.stage.grids.get_mut(body.grid)?;
            entry.watched = false;
            entry.cuts.clear();
            entry.structure = Some(Box::new(voxel_grid::Structure::resting(
                &entry.grid,
                gravity,
                supports.to_vec(),
            )));
        }
        self.send_structure(body.grid)
    }

    /// Lets the structure of the grid of a body go.
    fn end_landing(&mut self, body: &Body) {
        if let Some(entry) = self.stage.grids.get_mut(body.grid) {
            entry.structure = None;
        }
    }

    /// Takes what the thread found for a ticket and gives the structure
    /// back to its grid, with the bonds it gave way at.
    fn collect_structure(&mut self, ticket: u64, body: Option<&Body>) -> voxel_scene::Settling {
        let sim = &mut self.stage.sim;
        let place = sim.tickets.iter().position(|(sent, _)| *sent == ticket);
        let grid = place.map(|place| sim.tickets.swap_remove(place).1);
        let worked = sim
            .structurer
            .as_mut()
            .and_then(|structurer| structurer.collect(ticket));
        let (Some(worked), Some(grid)) = (worked, grid) else {
            return voxel_scene::Settling::Settled;
        };
        let Some(entry) = self.stage.grids.get_mut(grid) else {
            return voxel_scene::Settling::Settled;
        };
        if body.is_none_or(|body| body.grid != grid) {
            entry.watched = false;
            entry.cuts.clear();
            return voxel_scene::Settling::Settled;
        }
        entry.structure = Some(worked.structure);
        match worked.found {
            voxel_grid::Settling::Settled => voxel_scene::Settling::Settled,
            voxel_grid::Settling::Working => voxel_scene::Settling::Working,
            voxel_grid::Settling::Broken(severance) => {
                entry.cuts.push(severance);
                voxel_scene::Settling::Broken
            }
        }
    }

    /// Hands what the structure of a grid gave way at to its stress field,
    /// for the thread that finds the fracture to sever.
    fn add_structure_breaks(
        &mut self,
        slot: u32,
        grid: Handle,
    ) -> Result<(), voxel_scene::Failure> {
        let cuts = self
            .stage
            .grids
            .get_mut(grid)
            .map(|entry| std::mem::take(&mut entry.cuts))
            .unwrap_or_default();
        let (_, damage) = self.field(slot, grid)?;
        for severance in cuts {
            damage.add_severance(severance);
        }
        Ok(())
    }

    /// Hands the cracks of what the structure of a grid gave way at to its
    /// stress field, and keeps the breaks themselves.
    fn add_structure_cracks(
        &mut self,
        slot: u32,
        grid: Handle,
    ) -> Result<(), voxel_scene::Failure> {
        let cracks: Vec<voxel_grid::Severance> = self
            .stage
            .grids
            .get(grid)
            .map(|entry| {
                entry
                    .cuts
                    .iter()
                    .map(voxel_grid::Severance::cracks)
                    .collect()
            })
            .unwrap_or_default();
        let (_, damage) = self.field(slot, grid)?;
        for severance in cracks {
            damage.add_severance(severance);
        }
        Ok(())
    }

    /// Hands the stress fields and the holes of the pass to the thread that
    /// works fractures out, each with a picture of its grid as it is now,
    /// which shares the voxels of the grid and costs nothing to take, and
    /// with the collision data of the grid when the body has it, for the
    /// thread to make that of what the fracture leaves.
    fn start_fractures(&mut self, wanted: &[Analysis]) {
        let stage = &mut *self.stage;
        let mut damages: Vec<Option<Damage>> = std::mem::take(&mut stage.sim.damages)
            .into_iter()
            .map(Some)
            .collect();
        let mut carves = std::mem::take(&mut stage.sim.carves);
        let mut crushes = std::mem::take(&mut stage.sim.crushes);
        let world = &stage.sim.world;
        let jobs: Vec<(bool, Job)> = wanted
            .iter()
            .filter_map(|wanted| {
                let body = &wanted.body;
                let entry = stage.grids.get(body.grid)?;
                let slot = wanted.slot as usize;
                let version = entry.grid.version();
                let dims = entry.grid.dims();
                let ahead = entry
                    .collision
                    .as_ref()
                    .filter(|(at, _)| *at == version)
                    .map(|(_, voxels)| Arc::clone(voxels));
                let collision = ahead
                    .or_else(|| {
                        current_voxels(world, body).filter(|_| body.collider_version == version)
                    })
                    .filter(|voxels| voxels.dims() == [dims.x, dims.y, dims.z]);
                let (physical, materials) = collider_tables(&voxel_scene::build_changed_colliders(
                    &GridView {
                        dims,
                        version,
                        cells: entry.grid.cells(),
                        palette: entry.grid.palette(),
                    },
                    Vec::new(),
                ));
                let job = Job {
                    slot: wanted.slot,
                    grid: entry.grid.clone(),
                    damage: damages.get_mut(slot)?.take()?,
                    carves: carves.get_mut(slot).map(std::mem::take).unwrap_or_default(),
                    crushes: crushes
                        .get_mut(slot)
                        .map(std::mem::take)
                        .unwrap_or_default(),
                    anchor_below: body.anchor_below,
                    anchor_sides: body.anchor_sides,
                    dynamic: body.kind == BodyKind::Dynamic,
                    crumb: wanted.crumb,
                    tables: Tables {
                        physical,
                        materials,
                    },
                    collision,
                    chained: entry.chained == version,
                };
                Some((wanted.slow, job))
            })
            .collect();
        let (slow, quick): (Vec<_>, Vec<_>) = jobs.into_iter().partition(|(slow, _)| *slow);
        let sim = &mut stage.sim;
        for (lane, analyst, jobs) in [
            (false, &mut sim.analyst, quick),
            (true, &mut sim.slow_analyst, slow),
        ] {
            if wanted.iter().any(|wanted| wanted.slow == lane) {
                analyst
                    .get_or_insert_with(Analyst::new)
                    .start(jobs.into_iter().map(|(_, job)| job).collect());
            }
        }
    }

    /// Collects what the fractures of one lane of the earliest pass not yet
    /// collected for it found, by stress field, which waits for the thread
    /// of the lane when it has not finished.
    fn collect_fractures(&mut self, slow: bool) {
        let sim = &mut self.stage.sim;
        sim.prepared.clear();
        let analyst = if slow {
            &mut sim.slow_analyst
        } else {
            &mut sim.analyst
        };
        for done in analyst.as_mut().map(Analyst::collect).unwrap_or_default() {
            let slot = done.slot as usize;
            if sim.prepared.len() <= slot {
                sim.prepared.resize_with(slot + 1, || None);
            }
            sim.prepared[slot] = Some(done);
        }
    }

    /// What the fracture of a stress field of the pass collected last found,
    /// keeping the fracture. A fracture found in another state of the grid
    /// than the grid is in now, or with other anchors, is found again here.
    fn analyze(
        &mut self,
        slot: u32,
        grid: Handle,
        anchor_below: i32,
        anchor_sides: bool,
        dynamic: bool,
    ) -> Result<Option<Summary>, voxel_scene::Failure> {
        let stage = &mut *self.stage;
        let sim = &mut stage.sim;
        let Some(mut done) = sim.prepared.get_mut(slot as usize).and_then(Option::take) else {
            return Ok(None);
        };
        let Some(entry) = stage.grids.get(grid) else {
            return Ok(None);
        };
        if entry.grid.dims() != done.dims {
            return Ok(None);
        }
        let unchanged = entry.grid.version() == done.version
            && (anchor_below, anchor_sides, dynamic)
                == (done.anchor_below, done.anchor_sides, done.dynamic);
        sim.colliders = if unchanged {
            std::mem::take(&mut done.colliders)
        } else {
            Colliders::default()
        };
        let found = if unchanged {
            done.fracture
        } else {
            Fracture::analyze_sparing(
                &entry.grid,
                &done.damage,
                (anchor_below, anchor_sides),
                (dynamic, done.crumb),
                &Threads(sim.world.workers()),
            )
        };
        let crushed = done.damage.crushed();
        let summary = found.as_ref().map(|fracture| Summary {
            failed_voxels: u32::try_from(fracture.failed_cells().len()).unwrap_or(u32::MAX),
            solid_count: u32::try_from(fracture.groups(voxel_grid::Group::Solid).len())
                .unwrap_or(u32::MAX),
            failed_count: u32::try_from(fracture.groups(voxel_grid::Group::Failed).len())
                .unwrap_or(u32::MAX),
            retained: fracture
                .retained()
                .and_then(|index| i32::try_from(index).ok())
                .unwrap_or(-1),
            failed_mass: fracture.failed_mass(),
            crush_offered: crushed.offered,
            crush_passed: crushed.passed,
        });
        sim.fracture = found;
        Ok(summary)
    }

    /// The cells the kept fracture fails.
    fn failed_cells(&mut self) -> Vec<FailedCell> {
        self.kept()
            .map(|fracture| {
                fracture
                    .failed_cells()
                    .iter()
                    .map(|cell| FailedCell {
                        coord: coordinate(cell.coord),
                        material: u32::from(cell.material),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Describes a group of the kept fracture.
    fn component(&mut self, group: Group, index: u32) -> Component {
        let found = self
            .kept()
            .ok()
            .and_then(|fracture| fracture.groups(grid_group(group)).get(index as usize))
            .map(|found| Component {
                min: coordinate(found.min()),
                max: coordinate(found.max()),
                anchored: u32::from(found.anchored()),
                cell_count: u32::try_from(found.len()).unwrap_or(u32::MAX),
                mass: found.mass(),
            });
        found.unwrap_or(Component {
            min: [0; 3],
            max: [0; 3],
            anchored: 0,
            cell_count: 0,
            mass: 0.0,
        })
    }

    /// Forgets the kept fracture.
    fn end_fracture(&mut self) {
        self.stage.sim.fracture = None;
        self.stage.sim.colliders = Colliders::default();
    }

    /// The entity that owns a voxel body.
    fn owner(&mut self, body: Handle) -> Handle {
        self.stage.components.owner(ComponentKind::VoxelBody, body)
    }

    /// Clears the cells of a grid outside the retained group.
    fn retain(&mut self, grid: Handle) -> Result<(), voxel_scene::Failure> {
        let Some(fracture) = self.stage.sim.fracture.as_ref() else {
            return Err(failure("no fracture is kept"));
        };
        let Some(entry) = self.stage.grids.get_mut(grid) else {
            return Err(failure("the grid of the body is gone"));
        };
        fracture.retain_in(&mut entry.grid);
        let kept = self.stage.sim.colliders.kept.take();
        entry.chained = if kept.is_some() {
            entry.grid.version()
        } else {
            0
        };
        entry.collision = kept.map(|voxels| (entry.grid.version(), voxels));
        self.stage.sim.edited_grids.insert(grid);
        self.stage.palette_pending.insert(grid);
        Ok(())
    }

    /// Replaces the physics body of a voxel body to give it another kind.
    fn change_kind(
        &mut self,
        entity: Handle,
        body: &Body,
        kind: BodyKind,
        pose: &Transform,
        motion: &Motion,
    ) -> Result<Replaced, voxel_scene::Failure> {
        let stage = &mut *self.stage;
        if body.rigid.is_valid() {
            stage.remove_rigid_body(body.rigid);
            stage
                .components
                .clear_owner(ComponentKind::RigidBody, body.rigid);
            stage.record_removed(entity, ComponentKind::RigidBody, body.rigid);
        }
        if body.fixed.is_valid() {
            stage.remove_static_body(body.fixed);
            stage
                .components
                .clear_owner(ComponentKind::StaticBody, body.fixed);
            stage.record_removed(entity, ComponentKind::StaticBody, body.fixed);
        }
        let (rigid, fixed) = stage.new_physics_body(kind, pose, motion, body.grid);
        if rigid.is_valid() {
            stage.register(entity, ComponentKind::RigidBody, rigid);
        } else {
            stage.register(entity, ComponentKind::StaticBody, fixed);
        }
        stage.attach_body_slot(
            entity,
            &Body {
                rigid,
                fixed,
                kind,
                ..*body
            },
        );
        stage.refresh_component_active(entity);
        Ok(Replaced {
            rigid,
            fixed,
            grid: Handle::default(),
            entity: Handle::default(),
        })
    }

    /// Destroys a voxel body's physics body and grid and clears its records.
    fn destroy_body(
        &mut self,
        entity: Handle,
        handle: Handle,
        body: &Body,
    ) -> Result<(), voxel_scene::Failure> {
        self.stage.remove_body_parts(entity, handle, body);
        Ok(())
    }

    /// Creates the grid, physics body and entity of a piece of the kept
    /// fracture.
    fn create_piece(&mut self, piece: &Piece) -> Result<Replaced, voxel_scene::Failure> {
        let stage = &mut *self.stage;
        let taken = stage
            .sim
            .fracture
            .as_mut()
            .and_then(|fracture| {
                fracture
                    .groups_mut(grid_group(piece.group))
                    .get_mut(piece.index as usize)
            })
            .and_then(voxel_grid::Component::take_piece);
        let Some(mut grid) = taken else {
            return Err(failure("the piece is not available"));
        };
        grid.set_transform(&piece.transform);
        let source = stage
            .find(piece.source, ComponentKind::VoxelGrid)
            .unwrap_or_default();
        let entry = GridEntry::sharing(
            grid,
            [source, stage.sim.last_piece_grid]
                .into_iter()
                .filter_map(|handle| stage.grids.get(handle)),
        );
        let mut entry = entry;
        let ahead = match piece.group {
            Group::Solid => &mut stage.sim.colliders.solid,
            Group::Failed => &mut stage.sim.colliders.failed,
        };
        entry.collision = ahead
            .get_mut(piece.index as usize)
            .and_then(Option::take)
            .map(|voxels| (entry.grid.version(), voxels));
        let grid = stage.insert_grid(entry);
        stage.sim.last_piece_grid = grid;
        let (rigid, fixed) =
            stage.new_physics_body(piece.kind, &piece.transform, &piece.motion, grid);
        let name = format!("VoxelPiece{}", stage.components.next_name());
        let entity = stage
            .create_entity(Config {
                name,
                transform: piece.transform,
                parent: Handle::default(),
                active: true,
            })
            .map_err(|error| failure(error.message()))?;
        stage.register(entity, ComponentKind::VoxelGrid, grid);
        if rigid.is_valid() {
            stage.register(entity, ComponentKind::RigidBody, rigid);
        } else {
            stage.register(entity, ComponentKind::StaticBody, fixed);
        }
        stage.register(entity, ComponentKind::VoxelBody, piece.body);
        stage.components.set(entity, ComponentKind::VoxelGrid, grid);
        stage.attach_body_slot(
            entity,
            &Body {
                grid,
                rigid,
                fixed,
                kind: piece.kind,
                anchor_below: piece.anchor_below,
                anchor_sides: false,
                collider_version: 0,
                created_step: piece.created_step,
                source: piece.source_body,
                fragment: true,
            },
        );
        stage
            .world
            .inherit_state(piece.source, entity)
            .map_err(|error| failure(error.message()))?;
        stage.apply_activity();
        Ok(Replaced {
            rigid,
            fixed,
            grid,
            entity,
        })
    }

    /// Takes back part of the impulse two shapes stopped each other with:
    /// each rigid body is sped up by the impulse over its mass, at most by
    /// its share by mass of the limit.
    fn carry_on(
        &mut self,
        first: &ShapeRef,
        second: &ShapeRef,
        normal: Vec3,
        (impulse, limit): (f32, f32),
    ) {
        let world = &mut self.stage.sim.world;
        let bodies = [first, second].map(|shape| {
            (!shape.fixed.is_valid() && shape.rigid.is_valid())
                .then(|| rigid_of(shape.rigid))
                .filter(|&rigid| world.has_rigid_body(rigid))
        });
        let light = bodies
            .map(|rigid| rigid.map_or(0.0, |rigid| world.rigid_body_mut(rigid).inverse_mass()));
        let both = light[0] + light[1];
        if both <= 0.0 || !impulse.is_finite() || impulse <= 0.0 || !limit.is_finite() {
            return;
        }
        for (side, toward) in [(0, 1.0), (1, -1.0)] {
            if let Some(rigid) = bodies[side] {
                let speed = (impulse * light[side]).min(limit * (light[side] / both));
                let body = world.rigid_body_mut(rigid);
                let velocity = body.linear_velocity();
                body.set_linear_velocity(velocity + normal * (toward * speed));
            }
        }
    }

    /// Keeps a split and logs it.
    fn split(&mut self, split: &Split) {
        let stage = &mut *self.stage;
        stage.sim.splits.push(*split);
        stage.record(
            ChangeKind::VoxelBodySplit,
            split.source,
            split.piece,
            Some((ComponentKind::VoxelBody, split.body)),
        );
    }
}

/// The pose of a body the world no longer has.
fn identity_pose() -> Pose {
    Pose {
        transform: Transform::IDENTITY,
        motion: Motion::default(),
    }
}
