//! The stage as the host of the voxel body table's physics step: every effect
//! of the destruction pass that touches a grid, a physics body, an entity or
//! the change log is performed here.

use std::sync::Arc;

use voxel_grid::{Damage, Fracture};
use voxel_math::{Basis, Transform, Vec3};
use voxel_physics::World;
use voxel_physics::material::Material;
use voxel_physics::shape::Cuboid;
use voxel_physics::voxels::{PALETTE_SIZE, VoxelCollision};
use voxel_scene::{
    BodiesHost, Body, BodyKind, Collider, Component, ComponentKind, Config, FailedCell, GridView,
    Group, Impact, ImpactParams, Motion, Piece, Pose, Replaced, Settings as DestructionSettings,
    ShapeRef, Split, Summary,
};
use voxel_slot::Handle;

use crate::changes::ChangeKind;
use crate::physics::{plain_rigid, plain_static, rigid_of, static_of};
use crate::records::GridEntry;
use crate::stage::Stage;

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

    /// Replaces the shapes of the physics body of a voxel body.
    ///
    /// When the collider names the cells that changed and the body has the
    /// collision data of the same grid, that data is patched around those
    /// cells, which gives the same shape as building it from nothing for the
    /// cost of the cells that changed. A static or kinematic body is patched
    /// in place, so it keeps its contacts and only what lies near the changed
    /// cells is looked at again; the data of a rigid body is taken from it,
    /// patched and given back as a new shape, since its mass changes with it.
    fn set_colliders(
        &mut self,
        body: &Body,
        mut collider: Collider,
        debris: bool,
    ) -> Result<(), voxel_scene::Failure> {
        let world = &mut self.stage.sim.world;
        let Some(entry) = self.stage.grids.get(body.grid) else {
            return Err(failure("the grid of the body is gone"));
        };
        let cells = entry.grid.cells();
        let before = current_voxels(world, body).filter(|old| {
            !collider.changed.is_empty()
                && old.dims() == collider.dims
                && old.size() == collider.size
        });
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

    /// The destruction settings.
    fn settings(&mut self) -> DestructionSettings {
        self.stage.sim.settings
    }

    /// The impacts of the step that just ran that close fast enough. An
    /// impact of a debris body is left out: a crumb neither
    /// breaks what it strikes nor breaks further itself, so the rubble of a
    /// blast does not stress the building it rains on cell by cell, a
    /// thousand impacts a step.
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
                    && !debris(impact.shape_a)
                    && !debris(impact.shape_b)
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

    /// The boxes of the cells of a grid written since a version, when known.
    fn cells_changed_since(&mut self, grid: Handle, version: u64) -> Vec<([u32; 3], [u32; 3])> {
        self.stage.grids.get(grid).map_or_else(Vec::new, |entry| {
            entry
                .grid
                .cells_changed_since(version)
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

    /// Starts a destruction pass.
    fn begin_pass(&mut self) {
        let sim = &mut self.stage.sim;
        sim.splits.clear();
        sim.damages.clear();
        sim.fracture = None;
        sim.last_piece_grid = Handle::default();
    }

    /// Ends a destruction pass.
    fn end_pass(&mut self) {
        let sim = &mut self.stage.sim;
        sim.damages.clear();
        sim.fracture = None;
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

    /// Carves a hole out of the grid of a stress field.
    fn add_hole(
        &mut self,
        slot: u32,
        grid: Handle,
        pose: &Transform,
        hole: &voxel_scene::Hole,
    ) -> Result<(), voxel_scene::Failure> {
        let (grid, damage) = self.field(slot, grid)?;
        damage.add_hole(
            grid,
            pose,
            &voxel_grid::Hole {
                point: hole.point,
                soft_radius: hole.soft_radius,
                medium_radius: hole.medium_radius,
                hard_radius: hole.hard_radius,
            },
        );
        Ok(())
    }

    /// Finds what the stress of a field breaks, keeping the fracture.
    fn analyze(
        &mut self,
        slot: u32,
        grid: Handle,
        anchor_below: i32,
        anchor_sides: bool,
        dynamic: bool,
    ) -> Result<Option<Summary>, voxel_scene::Failure> {
        let Some(entry) = self.stage.grids.get(grid) else {
            return Err(failure("the grid of the body is gone"));
        };
        let Some(damage) = self.stage.sim.damages.get(slot as usize) else {
            return Err(failure("the stress field is missing"));
        };
        let found = Fracture::analyze(&entry.grid, damage, anchor_below, anchor_sides, dynamic);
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
        });
        self.stage.sim.fracture = found;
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
