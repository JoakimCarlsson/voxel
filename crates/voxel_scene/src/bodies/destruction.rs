//! The destruction pass: the step's impacts become stress in the grids of the
//! bodies they hit and its holes carve the grids they reach, the cells that
//! fail break off and split the bodies into pieces, and the pieces become
//! bodies of their own.

use voxel_grid::{Color, VOXEL_SIZE_METERS};
use voxel_math::{Transform, Vec3, select_max, select_min};
use voxel_slot::Handle;

use super::{Bodies, Body, Host, Kind, colliders};
use crate::runtime::Failure;

/// Physics steps after creation during which a body is treated as settling.
const SETTLE_STEPS: u64 = 8;

/// The most voxels a pass breaks off.
const BREAK_LIMIT: usize = 4096;

/// The most impacts a pass turns into damage: the strongest, by impulse. The
/// rubble of a blast strikes the ground and the building thousands of times
/// in a step, and the stress of each costs the cells it reaches, while the
/// strongest few break all that the rest would.
const IMPACT_LIMIT: usize = 64;

/// Radians a second a light piece is set spinning at when it comes loose,
/// about an axis of its own, so that what breaks does not move as one.
const SPIN_KICK: f32 = 0.5;

/// Kilograms from which on a piece is too heavy to be set spinning.
const SPIN_MASS_LIMIT: f32 = 1000.0;

/// The share of its soft radius a hole may reach beyond it where its edge
/// bulges.
const HOLE_BULGE: f32 = 1.3;

/// Passes between the one that starts a fracture and the one that applies
/// it: the steps the host has to work the fracture out in without anything
/// waiting for it.
const LATENCY: u64 = 3;

/// The most hits held for the bodies whose fractures are being worked out.
const HELD_LIMIT: usize = 8 * IMPACT_LIMIT;

/// The destruction settings of a scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Whether anything breaks.
    pub enabled: bool,
    /// The slowest impact that does damage.
    pub minimum_impact_speed: f32,
    /// How far the stress of an impact spreads.
    pub stress_falloff_radius: f32,
    /// The widest damage an impact does.
    pub maximum_damage_radius: f32,
}

/// The counters of a pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Impacts that did damage.
    pub impacts: u32,
    /// Cells that failed.
    pub failed_voxels: u32,
    /// Bodies the pass created.
    pub bodies_created: u32,
}

/// A shape of a body, as the physics world names it; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeRef {
    /// The rigid body, when the shape belongs to one.
    pub rigid: Handle,
    /// The static body, when the shape belongs to one.
    pub fixed: Handle,
    /// The index of the shape.
    pub shape: u32,
}

/// An impact at one touching point; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// The first shape.
    pub shape_a: ShapeRef,
    /// The second shape.
    pub shape_b: ShapeRef,
    /// Where they touch.
    pub point: Vec3,
    /// The contact normal, from the first shape to the second.
    pub normal: Vec3,
    /// How fast they approach.
    pub closing_speed: f32,
    /// The impulse of the contact.
    pub impulse: f32,
}

/// A blow struck at a point of the world by nothing the physics knows of,
/// such as an explosion: it damages every voxel body it reaches as an impact
/// there would.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Where it strikes.
    pub point: Vec3,
    /// The unit direction it pushes along, which what breaks off flies in.
    pub direction: Vec3,
    /// Its impulse in newton seconds.
    pub impulse: f32,
    /// The fastest what breaks off may fly, in metres a second.
    pub speed: f32,
}

/// A hole carved at a point of the world: a ragged ball that removes soft
/// materials throughout, harder ones only nearer its middle and the hardest
/// nowhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    /// The middle of the hole.
    pub point: Vec3,
    /// Metres within which the softest class of materials is removed.
    pub soft_radius: f32,
    /// Metres within which the middle class is removed as well.
    pub medium_radius: f32,
    /// Metres within which the hard class is removed as well.
    pub hard_radius: f32,
}

/// One hole to carve out of one grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carve {
    /// The index of the stress field of the grid.
    pub slot: u32,
    /// The grid.
    pub grid: Handle,
    /// The pose of the body that owns the grid.
    pub pose: Transform,
    /// The index of the hole among the holes of the pass.
    pub hole: u32,
}

/// One fracture a pass is going to ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Analysis {
    /// The index of the stress field.
    pub slot: u32,
    /// The body as it is when the fracture is asked for: its grid, its
    /// anchors, how it is simulated, its physics body and the version of the
    /// grid its colliders were built from.
    pub body: Body,
}

/// How an impact spreads over a grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImpactParams {
    /// The widest damage.
    pub radius: f32,
    /// How far the stress spreads.
    pub falloff_radius: f32,
    /// The length of a physics step.
    pub fixed_step_seconds: f32,
}

/// The pose and velocities of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// The transform of the body.
    pub transform: Transform,
    /// The motion of the body.
    pub motion: Motion,
}

/// The linear and angular velocity handed to a new physics body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// Linear velocity.
    pub linear: Vec3,
    /// Angular velocity.
    pub angular: Vec3,
}

/// A cell that failed under stress; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailedCell {
    /// The cell's coordinate.
    pub coord: [u32; 3],
    /// The material it held.
    pub material: u32,
}

/// What a fracture found; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// Cells that failed.
    pub failed_voxels: u32,
    /// Groups of cells that held.
    pub solid_count: u32,
    /// Groups of cells that failed.
    pub failed_count: u32,
    /// The solid group the source keeps, negative for none.
    pub retained: i32,
    /// The mass of the failed cells.
    pub failed_mass: f32,
}

/// One group of cells of a fracture; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Component {
    /// The least coordinate.
    pub min: [u32; 3],
    /// The greatest coordinate.
    pub max: [u32; 3],
    /// Nonzero when the group is anchored.
    pub anchored: u32,
    /// The cells in the group.
    pub cell_count: u32,
    /// The mass of the group in kilograms; zero for the group the source
    /// keeps.
    pub mass: f32,
}

/// The two kinds of group a fracture finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Cells that held.
    Solid,
    /// Cells that failed.
    Failed,
}

/// A voxel broken off a body; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Break {
    /// The entity of the body.
    pub entity: Handle,
    /// The body.
    pub body: Handle,
    /// Where the voxel was.
    pub position: Vec3,
    /// How the voxel was moving.
    pub velocity: Vec3,
    /// The material of the voxel.
    pub material: u8,
    /// The colour of the voxel.
    pub color: Color,
}

/// A body that split off a piece, or kept the rest; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split {
    /// The entity of the source body.
    pub source: Handle,
    /// The entity of the piece.
    pub piece: Handle,
    /// The body of the piece.
    pub body: Handle,
    /// Nonzero when the piece is the source itself.
    pub retained_source: u8,
}

/// The physics bodies a voxel body now has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replaced {
    /// The rigid body, for a dynamic body.
    pub rigid: Handle,
    /// The static body, for any other.
    pub fixed: Handle,
    /// The grid of a new piece.
    pub grid: Handle,
    /// The entity of a new piece.
    pub entity: Handle,
}

/// A piece of a fracture to make a body of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// The entity of the source body, whose groups and activity the piece
    /// inherits.
    pub source: Handle,
    /// The kind of group.
    pub group: Group,
    /// The index of the group.
    pub index: u32,
    /// How the piece is simulated.
    pub kind: Kind,
    /// The anchor layer of the piece.
    pub anchor_below: i32,
    /// The pose of the piece.
    pub transform: Transform,
    /// The velocities of the piece when it is dynamic.
    pub motion: Motion,
    /// The handle the piece's body is stored under.
    pub body: Handle,
    /// The physics step during which the piece is made.
    pub created_step: u64,
}

/// Which group of a fracture becomes a body, and how.
#[derive(Clone, Copy)]
struct PieceSpec {
    /// The entity of the source body.
    source: Handle,
    /// The kind of group.
    group: Group,
    /// The index of the group.
    index: u32,
    /// How the piece is simulated.
    kind: Kind,
    /// The anchor layer of the source body.
    anchor_below: i32,
}

/// The stress and impulse a body gathered during a pass, kept until a later
/// pass applies the fracture that was started for it.
pub(super) struct Damage {
    /// The body.
    body: Handle,
    /// The index of its stress field.
    slot: u32,
    /// The impulse, summed along the directions of the impacts.
    impulse: Vec3,
    /// The fastest closing speed.
    closing_speed: f32,
}

/// The fractures one pass started, which a later pass applies.
pub(super) struct Flight {
    /// The physics step whose pass applies the fractures.
    due: u64,
    /// The damage of the bodies the fractures were started for, in index
    /// order.
    damages: Vec<Damage>,
}

/// A hit on a body whose fracture was being worked out, kept for a later
/// pass.
pub(super) struct HeldHit {
    /// The body.
    body: Handle,
    /// Where and how hard it was hit, the point and the direction in the
    /// space of the body.
    hit: Hit,
    /// The impulse of the hit.
    impulse: f32,
}

/// Where and how hard one body is hit.
#[derive(Clone, Copy)]
pub(super) struct Hit {
    /// The point in world space.
    world: Vec3,
    /// The direction the impulse acts along.
    direction: Vec3,
    /// How fast the shapes approach.
    closing_speed: f32,
}

/// The bodies of a pass by the index of their physics bodies.
#[derive(Default)]
struct Owners {
    /// The voxel body of each rigid body index.
    rigid: Vec<Handle>,
    /// The voxel body of each static body index.
    fixed: Vec<Handle>,
}

impl Owners {
    /// Records the voxel body of a physics body.
    fn set(list: &mut Vec<Handle>, index: u32, body: Handle) {
        let index = index as usize;
        if list.len() <= index {
            list.resize(index + 1, Handle::default());
        }
        list[index] = body;
    }

    /// The voxel body that owns a shape, or an invalid handle.
    fn body_of(&self, bodies: &Bodies, shape: &ShapeRef) -> Handle {
        let (list, index) = if shape.fixed.is_valid() {
            (&self.fixed, shape.fixed.index)
        } else {
            (&self.rigid, shape.rigid.index)
        };
        let Some(&handle) = list.get(index as usize).filter(|handle| handle.is_valid()) else {
            return Handle::default();
        };
        let Some(state) = bodies.get(handle) else {
            return Handle::default();
        };
        let same = if shape.fixed.is_valid() {
            state.fixed == shape.fixed
        } else {
            state.rigid == shape.rigid
        };
        if same { handle } else { Handle::default() }
    }
}

/// Whether the body is old enough to take damage.
fn settled(bodies: &Bodies, handle: Handle) -> bool {
    !handle.is_valid()
        || bodies
            .get(handle)
            .is_none_or(|body| bodies.physics_step - body.created_step >= SETTLE_STEPS)
}

/// The damage a pass has gathered so far.
#[derive(Default)]
struct Pass {
    /// The damage of each damaged body, in the order they were first hit.
    damages: Vec<Damage>,
    /// The place of the damage of each body in `damages`, by body index.
    indices: Vec<Option<usize>>,
    /// Whether the fracture of each body is being worked out, by body index.
    busy: Vec<bool>,
}

impl Pass {
    /// Whether the fracture of a body is being worked out, so that the body
    /// takes no damage in this pass.
    fn is_busy(&self, handle: Handle) -> bool {
        self.busy
            .get(handle.index as usize)
            .copied()
            .unwrap_or(false)
    }

    /// The damage of a body, made when the body has none yet; none for a
    /// handle the pass does not know.
    fn damage_of(&mut self, handle: Handle) -> Option<&mut Damage> {
        let entry = self.indices.get_mut(handle.index as usize)?;
        let damages = &mut self.damages;
        let position = *entry.get_or_insert_with(|| {
            damages.push(Damage {
                body: handle,
                slot: u32::try_from(damages.len()).unwrap_or(u32::MAX),
                impulse: Vec3::ZERO,
                closing_speed: 0.0,
            });
            damages.len() - 1
        });
        damages.get_mut(position)
    }
}

/// A direction of length one that looks random and follows from `seed` alone.
fn scattered_axis(seed: u64) -> Vec3 {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    let mut next = || {
        state ^= state >> 29;
        state = state.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        state ^= state >> 32;
        ((state >> 40) as f32 / 8_388_608.0) - 1.0
    };
    let found = Vec3::new(next(), next(), next());
    let length = found.length();
    if length > 1.0e-3 {
        found / length
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    }
}

impl Bodies {
    /// Adds the stress of one hit to the body it hit. A hit on a body whose
    /// fracture is being worked out is held, where it struck the body, for
    /// the pass after that fracture is applied, up to [`HELD_LIMIT`] of
    /// them.
    fn accumulate<H: Host>(
        &mut self,
        host: &mut H,
        pass: &mut Pass,
        handle: Handle,
        hit: &Hit,
        impulse: f32,
        settings: &Settings,
    ) -> Result<(), Failure> {
        let Some(&body) = self.get(handle) else {
            return Ok(());
        };
        if pass.is_busy(handle) {
            if self.held_hits.len() < HELD_LIMIT {
                let pose = host.pose(&body).transform;
                let inverse = pose.basis.transposed();
                self.held_hits.push(HeldHit {
                    body: handle,
                    hit: Hit {
                        world: inverse * (hit.world - pose.origin),
                        direction: inverse * hit.direction,
                        closing_speed: hit.closing_speed,
                    },
                    impulse,
                });
            }
            return Ok(());
        }
        let Some(found) = pass.damage_of(handle) else {
            return Ok(());
        };
        found.impulse += hit.direction * impulse;
        found.closing_speed = select_max(found.closing_speed, hit.closing_speed);
        let slot = found.slot;
        let pose = host.pose(&body).transform;
        let params = ImpactParams {
            radius: settings.maximum_damage_radius,
            falloff_radius: settings.stress_falloff_radius,
            fixed_step_seconds: host.fixed_step_seconds(),
        };
        host.add_damage(slot, body.grid, &pose, hit.world, impulse, &params)
    }

    /// Applies the fractures that are due, then turns this step's impacts,
    /// blows and holes into damage and starts the fractures of the bodies
    /// they damaged.
    ///
    /// What a step breaks comes away [`LATENCY`] steps later: the host works
    /// a fracture out between the two passes, away from the thread that
    /// steps the scene, and a pass costs that thread the damage it notes and
    /// the pieces it makes. A body that is gone by then is passed over.
    pub(super) fn process_destruction<H: Host>(&mut self, host: &mut H) -> Result<(), Failure> {
        self.physics_step += 1;
        self.outcome.stats = Stats::default();
        self.outcome.breaks.clear();
        host.begin_pass();
        while self
            .flights
            .front()
            .is_some_and(|flight| flight.due <= self.physics_step)
        {
            let Some(flight) = self.flights.pop_front() else {
                break;
            };
            host.collect_fractures();
            for damage in &flight.damages {
                self.fracture(host, damage)?;
            }
        }
        let settings = host.settings();
        if !settings.enabled {
            return Ok(());
        }
        let impacts = host.impacts(settings.minimum_impact_speed);
        let blows = host.take_blows();
        let holes = host.take_holes();
        if impacts.is_empty()
            && blows.is_empty()
            && holes.is_empty()
            && self.held_hits.is_empty()
            && self.held_holes.is_empty()
        {
            return Ok(());
        }
        let outcome = self.destroy(host, &impacts, (&blows, &holes), &settings);
        host.end_pass();
        outcome
    }

    /// Every body with its pose and the size of its grid in metres, in index
    /// order; with `settled_only`, only the bodies old enough to take damage.
    fn placed<H: Host>(&self, host: &mut H, settled_only: bool) -> Vec<(Handle, Transform, Vec3)> {
        let mut placed = Vec::new();
        for &handle in self.table.handles() {
            let Some(body) = self.table.get(handle) else {
                continue;
            };
            if settled_only && !settled(self, handle) {
                continue;
            }
            let Some(dims) = host.grid_view(body.grid).map(|view| view.dims) else {
                continue;
            };
            let size = Vec3::new(dims.x as f32, dims.y as f32, dims.z as f32) * VOXEL_SIZE_METERS;
            placed.push((handle, host.pose(body).transform, size));
        }
        placed
    }
}

/// Returns the middle and the half extent of the world box of a body's grid,
/// `size` in metres from `transform`'s origin along its axes.
fn world_box(transform: &Transform, size: Vec3) -> (Vec3, Vec3) {
    let center = transform.transform_point(size * 0.5);
    let half = size * 0.5;
    let basis = &transform.basis;
    let extent = Vec3::new(
        half.x * basis.x.x.abs() + half.y * basis.y.x.abs() + half.z * basis.z.x.abs(),
        half.x * basis.x.y.abs() + half.y * basis.y.y.abs() + half.z * basis.z.y.abs(),
        half.x * basis.x.z.abs() + half.y * basis.y.z.abs() + half.z * basis.z.z.abs(),
    );
    (center, extent)
}

/// Tells whether the world box of a body's grid overlaps the world box
/// `low..high`.
fn overlaps_world(transform: &Transform, size: Vec3, (low, high): (Vec3, Vec3)) -> bool {
    let (center, extent) = world_box(transform, size);
    center.x + extent.x >= low.x
        && center.x - extent.x <= high.x
        && center.y + extent.y >= low.y
        && center.y - extent.y <= high.y
        && center.z + extent.z >= low.z
        && center.z - extent.z <= high.z
}

/// Tells whether a body is a crumb destruction made, no more than debris
/// size along any axis, `size` its grid in metres. A hole does not carve a
/// crumb: a blast already flings it, and carving the
/// hundreds of crumbs around a blast costs a fracture each.
fn body_is_crumb(body: Option<&Body>, size: Vec3) -> bool {
    let most = colliders::DEBRIS_MAX_EXTENT as f32 * VOXEL_SIZE_METERS + 1.0e-3;
    body.is_some_and(|body| body.fragment) && size.x <= most && size.y <= most && size.z <= most
}

impl Bodies {
    /// Carves every hole out of each body it reaches: one whose grid, grown
    /// by the reach of the hole, holds its middle, other than a crumb. A
    /// hole that reaches a body whose fracture is being worked out is held
    /// for that body and carved by the pass after the fracture is applied;
    /// the holes held so far come first. The host is handed every hole of
    /// every body at once, so it may carve the bodies side by side.
    fn carve<H: Host>(
        &mut self,
        host: &mut H,
        fresh: &[Hole],
        pass: &mut Pass,
    ) -> Result<(), Failure> {
        let held = std::mem::take(&mut self.held_holes);
        if fresh.is_empty() && held.is_empty() {
            return Ok(());
        }
        let mut holes: Vec<Hole> = Vec::with_capacity(held.len() + fresh.len());
        let mut carves: Vec<Carve> = Vec::new();
        for (handle, hole) in held {
            let Some(&body) = self.get(handle) else {
                continue;
            };
            if pass.is_busy(handle) {
                self.held_holes.push((handle, hole));
                continue;
            }
            let Some(slot) = pass.damage_of(handle).map(|found| found.slot) else {
                continue;
            };
            carves.push(Carve {
                slot,
                grid: body.grid,
                pose: host.pose(&body).transform,
                hole: u32::try_from(holes.len()).unwrap_or(u32::MAX),
            });
            holes.push(hole);
        }
        let first = u32::try_from(holes.len()).unwrap_or(u32::MAX);
        holes.extend_from_slice(fresh);
        self.carve_fresh(host, fresh, first, pass, &mut carves);
        host.add_holes(&carves, &holes)
    }

    /// Lists the carving of the holes made since the last pass, `first` the
    /// index of the first of them among the holes the host is handed. Bodies
    /// are tried in index order, each with the holes near it along x, in the
    /// order they were made, and a body made a step ago is carved like any
    /// other.
    fn carve_fresh<H: Host>(
        &mut self,
        host: &mut H,
        holes: &[Hole],
        first: u32,
        pass: &mut Pass,
        carves: &mut Vec<Carve>,
    ) {
        if holes.is_empty() {
            return;
        }
        let reach_of =
            |hole: &Hole| select_max(hole.soft_radius, 0.0) * HOLE_BULGE + VOXEL_SIZE_METERS;
        let (low, high) = holes.iter().fold(
            (
                Vec3::new(f32::MAX, f32::MAX, f32::MAX),
                Vec3::new(f32::MIN, f32::MIN, f32::MIN),
            ),
            |(low, high), hole| {
                let reach = Vec3::new(1.0, 1.0, 1.0) * reach_of(hole);
                (low.min(hole.point - reach), high.max(hole.point + reach))
            },
        );
        let within: Vec<(Handle, Transform, Vec3)> = self
            .placed(host, false)
            .into_iter()
            .filter(|&(handle, transform, size)| {
                !body_is_crumb(self.get(handle), size)
                    && overlaps_world(&transform, size, (low, high))
            })
            .collect();
        self.outcome.stats.impacts += u32::try_from(holes.len()).unwrap_or(u32::MAX);
        let widest = holes.iter().map(reach_of).fold(0.0, f32::max);
        let mut by_x: Vec<u32> = (0..u32::try_from(holes.len()).unwrap_or(u32::MAX)).collect();
        by_x.sort_by(|&a, &b| {
            holes[a as usize]
                .point
                .x
                .total_cmp(&holes[b as usize].point.x)
        });
        let mut near: Vec<u32> = Vec::new();
        for &(handle, transform, size) in &within {
            let (center, extent) = world_box(&transform, size);
            let from = center.x - extent.x - widest;
            let to = center.x + extent.x + widest;
            let start = by_x.partition_point(|&index| holes[index as usize].point.x < from);
            near.clear();
            near.extend(
                by_x[start..]
                    .iter()
                    .take_while(|&&index| holes[index as usize].point.x <= to)
                    .copied(),
            );
            near.sort_unstable();
            for &index in &near {
                let hole = &holes[index as usize];
                let reach = reach_of(hole);
                let local = transform.basis.transposed() * (hole.point - transform.origin);
                let inside = local.x >= -reach
                    && local.y >= -reach
                    && local.z >= -reach
                    && local.x <= size.x + reach
                    && local.y <= size.y + reach
                    && local.z <= size.z + reach;
                let Some(&body) = self.get(handle).filter(|_| inside) else {
                    continue;
                };
                if pass.is_busy(handle) {
                    self.held_holes.push((handle, *hole));
                    continue;
                }
                let Some(slot) = pass.damage_of(handle).map(|found| found.slot) else {
                    continue;
                };
                carves.push(Carve {
                    slot,
                    grid: body.grid,
                    pose: transform,
                    hole: first + index,
                });
            }
        }
    }

    /// Adds the stress of every blow to each settled body it reaches: one
    /// whose grid, grown by the damage radius, holds the point of the blow.
    /// Bodies are tried in index order.
    fn strike<H: Host>(
        &mut self,
        host: &mut H,
        blows: &[Blow],
        pass: &mut Pass,
        settings: &Settings,
    ) -> Result<(), Failure> {
        if blows.is_empty() {
            return Ok(());
        }
        let reach = settings.maximum_damage_radius;
        let within = self.placed(host, true);
        for blow in blows {
            self.outcome.stats.impacts += 1;
            let hit = Hit {
                world: blow.point,
                direction: blow.direction,
                closing_speed: blow.speed,
            };
            for &(handle, transform, size) in &within {
                let local = transform.basis.transposed() * (blow.point - transform.origin);
                let inside = local.x >= -reach
                    && local.y >= -reach
                    && local.z >= -reach
                    && local.x <= size.x + reach
                    && local.y <= size.y + reach
                    && local.z <= size.z + reach;
                if inside {
                    self.accumulate(host, pass, handle, &hit, blow.impulse, settings)?;
                }
            }
        }
        Ok(())
    }

    /// Accumulates the damage of the hits held for the bodies whose
    /// fractures were being worked out, of the impacts, the blows and the
    /// holes, then starts the fracture of each damaged body, in index order,
    /// for the pass [`LATENCY`] steps on to apply. A body whose fracture is
    /// still being worked out takes no damage meanwhile, so that its
    /// fracture is found in the grid it is applied to.
    fn destroy<H: Host>(
        &mut self,
        host: &mut H,
        impacts: &[Impact],
        (blows, holes): (&[Blow], &[Hole]),
        settings: &Settings,
    ) -> Result<(), Failure> {
        let mut owners = Owners::default();
        let mut pass = Pass::default();
        for &handle in self.table.handles() {
            if let Some(body) = self.table.get(handle) {
                if body.rigid.is_valid() {
                    Owners::set(&mut owners.rigid, body.rigid.index, handle);
                }
                if body.fixed.is_valid() {
                    Owners::set(&mut owners.fixed, body.fixed.index, handle);
                }
            }
            if pass.indices.len() <= handle.index as usize {
                pass.indices.resize(handle.index as usize + 1, None);
            }
        }
        pass.busy.resize(pass.indices.len(), false);
        for flight in &self.flights {
            for damage in &flight.damages {
                if let Some(busy) = pass.busy.get_mut(damage.body.index as usize) {
                    *busy = true;
                }
            }
        }
        for held in std::mem::take(&mut self.held_hits) {
            let Some(&body) = self.get(held.body) else {
                continue;
            };
            let pose = host.pose(&body).transform;
            let hit = Hit {
                world: pose.transform_point(held.hit.world),
                direction: pose.basis * held.hit.direction,
                closing_speed: held.hit.closing_speed,
            };
            self.accumulate(host, &mut pass, held.body, &hit, held.impulse, settings)?;
        }
        let mut strongest: Vec<&Impact> = impacts
            .iter()
            .filter(|impact| impact.closing_speed >= settings.minimum_impact_speed)
            .collect();
        if strongest.len() > IMPACT_LIMIT {
            strongest.sort_by(|a, b| b.impulse.total_cmp(&a.impulse));
            strongest.truncate(IMPACT_LIMIT);
        }
        for impact in strongest {
            let first = owners.body_of(self, &impact.shape_a);
            let second = owners.body_of(self, &impact.shape_b);
            if !settled(self, first) || !settled(self, second) {
                continue;
            }
            self.outcome.stats.impacts += 1;
            let offset = VOXEL_SIZE_METERS * 0.25;
            let toward = Hit {
                world: impact.point - impact.normal * offset,
                direction: -impact.normal,
                closing_speed: impact.closing_speed,
            };
            self.accumulate(host, &mut pass, first, &toward, impact.impulse, settings)?;
            let away = Hit {
                world: impact.point + impact.normal * offset,
                direction: impact.normal,
                closing_speed: impact.closing_speed,
            };
            self.accumulate(host, &mut pass, second, &away, impact.impulse, settings)?;
        }
        self.strike(host, blows, &mut pass, settings)?;
        self.carve(host, holes, &mut pass)?;
        let mut damages = pass.damages;
        if damages.is_empty() {
            return Ok(());
        }
        damages.sort_by_key(|item| item.body.index);
        let wanted: Vec<Analysis> = damages
            .iter()
            .filter_map(|damage| {
                let body = *self.table.get(damage.body)?;
                Some(Analysis {
                    slot: damage.slot,
                    body,
                })
            })
            .collect();
        host.start_fractures(&wanted);
        self.flights.push_back(Flight {
            due: self.physics_step + LATENCY,
            damages,
        });
        Ok(())
    }

    /// Breaks the cells of one damaged body as the fracture started for it
    /// found, keeps or removes what is left of it and makes bodies of the
    /// pieces that came off.
    fn fracture<H: Host>(&mut self, host: &mut H, damage: &Damage) -> Result<(), Failure> {
        let handle = damage.body;
        let Some(&body) = self.table.get(handle) else {
            return Ok(());
        };
        let dynamic = body.kind == Kind::Dynamic;
        let Some(summary) = host.analyze(
            damage.slot,
            body.grid,
            body.anchor_below,
            body.anchor_sides,
            dynamic,
        )?
        else {
            return Ok(());
        };
        let outcome = self.apply_fracture(host, damage, &body, &summary);
        host.end_fracture();
        outcome
    }

    /// Applies the fracture the host kept to the body it was found in.
    fn apply_fracture<H: Host>(
        &mut self,
        host: &mut H,
        damage: &Damage,
        body: &Body,
        summary: &Summary,
    ) -> Result<(), Failure> {
        let handle = damage.body;
        self.outcome.stats.failed_voxels += summary.failed_voxels;
        let pose = host.pose(body);
        let transform = pose.transform;
        let motion = pose.motion;
        let source = host.owner(handle);
        let source_kind = body.kind;
        self.record_breaks(host, source, handle, body, &pose);

        let retained = u32::try_from(summary.retained).ok();
        if let Some(index) = retained {
            let kept = host.component(Group::Solid, index);
            host.retain(body.grid)?;
            let kind = if source_kind != Kind::Dynamic && kept.anchored != 0 {
                source_kind
            } else {
                Kind::Dynamic
            };
            let replaced = if body.kind == kind {
                None
            } else {
                Some(host.change_kind(source, body, kind, &transform, &motion)?)
            };
            if let Some(stored) = self.get_mut(handle)
                && let Some(replaced) = replaced
            {
                stored.kind = kind;
                stored.rigid = replaced.rigid;
                stored.fixed = replaced.fixed;
                stored.collider_version = 0;
            }
            host.split(&Split {
                source,
                piece: source,
                body: handle,
                retained_source: 1,
            });
        } else {
            host.destroy_body(source, handle, body)?;
            self.remove(handle);
        }

        for index in 0..summary.solid_count {
            if retained == Some(index) {
                continue;
            }
            let anchored = host.component(Group::Solid, index).anchored != 0;
            let kind = if source_kind != Kind::Dynamic && anchored {
                source_kind
            } else {
                Kind::Dynamic
            };
            let spec = PieceSpec {
                source,
                group: Group::Solid,
                index,
                kind,
                anchor_below: body.anchor_below,
            };
            self.make_piece(host, &spec, &transform, &motion)?;
        }

        let released_impulse = damage.impulse.length();
        let released_speed = select_min(
            released_impulse / select_max(summary.failed_mass, 0.001),
            damage.closing_speed,
        );
        let released_velocity = if source_kind == Kind::Static && released_impulse > 0.0 {
            damage.impulse * (released_speed / released_impulse)
        } else if source_kind == Kind::Static {
            Vec3::ZERO
        } else {
            motion.linear
        };
        let released = Motion {
            linear: released_velocity,
            angular: motion.angular,
        };
        for index in 0..summary.failed_count {
            let spec = PieceSpec {
                source,
                group: Group::Failed,
                index,
                kind: Kind::Dynamic,
                anchor_below: -1,
            };
            self.make_piece(host, &spec, &transform, &released)?;
        }
        Ok(())
    }

    /// Records the voxels the fracture broke off, up to the limit.
    fn record_breaks<H: Host>(
        &mut self,
        host: &mut H,
        source: Handle,
        handle: Handle,
        body: &Body,
        pose: &Pose,
    ) {
        let cells = host.failed_cells();
        let colors: Vec<Color> = host
            .grid_view(body.grid)
            .map(|view| view.palette.iter().map(|material| material.color).collect())
            .unwrap_or_default();
        let size = VOXEL_SIZE_METERS;
        for cell in cells {
            if self.outcome.breaks.len() >= BREAK_LIMIT {
                break;
            }
            let local = Vec3::new(
                (cell.coord[0] as f32 + 0.5) * size,
                (cell.coord[1] as f32 + 0.5) * size,
                (cell.coord[2] as f32 + 0.5) * size,
            );
            let world = pose.transform.transform_point(local);
            let material = cell.material as u8;
            self.outcome.breaks.push(Break {
                entity: source,
                body: handle,
                position: world,
                velocity: pose.motion.linear
                    + pose.motion.angular.cross(world - pose.transform.origin),
                material,
                color: colors.get(usize::from(material)).copied().unwrap_or(Color {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                }),
            });
        }
    }

    /// Makes a body of one group of the kept fracture, and reports the split.
    /// The piece is never held at its sides, whatever its source was. A
    /// dynamic piece lighter than [`SPIN_MASS_LIMIT`] is set spinning at
    /// [`SPIN_KICK`] about an axis that follows from the step and its handle.
    fn make_piece<H: Host>(
        &mut self,
        host: &mut H,
        spec: &PieceSpec,
        source_transform: &Transform,
        motion: &Motion,
    ) -> Result<(), Failure> {
        let PieceSpec {
            source,
            group,
            index,
            kind,
            anchor_below,
        } = *spec;
        let component = host.component(group, index);
        let size = VOXEL_SIZE_METERS;
        let mut transform = *source_transform;
        transform.origin = source_transform.transform_point(Vec3::new(
            component.min[0] as f32 * size,
            component.min[1] as f32 * size,
            component.min[2] as f32 * size,
        ));
        let handle = self.insert(Body {
            grid: Handle::default(),
            rigid: Handle::default(),
            fixed: Handle::default(),
            kind,
            anchor_below: anchor_below - i32::try_from(component.min[1]).unwrap_or(0),
            anchor_sides: false,
            collider_version: 0,
            created_step: self.physics_step,
            fragment: true,
        });
        let spin = if kind == Kind::Dynamic && component.mass < SPIN_MASS_LIMIT {
            let seed = (self.physics_step << 32) ^ u64::from(handle.index);
            scattered_axis(seed) * SPIN_KICK
        } else {
            Vec3::ZERO
        };
        let piece = Piece {
            source,
            group,
            index,
            kind,
            anchor_below: anchor_below - i32::try_from(component.min[1]).unwrap_or(0),
            transform,
            motion: Motion {
                linear: motion.linear,
                angular: motion.angular + spin,
            },
            body: handle,
            created_step: self.physics_step,
        };
        let created = match host.create_piece(&piece) {
            Ok(created) => created,
            Err(failure) => {
                self.remove(handle);
                return Err(failure);
            }
        };
        if let Some(stored) = self.get_mut(handle) {
            stored.grid = created.grid;
            stored.rigid = created.rigid;
            stored.fixed = created.fixed;
        }
        host.split(&Split {
            source,
            piece: created.entity,
            body: handle,
            retained_source: 0,
        });
        self.outcome.stats.bodies_created += 1;
        Ok(())
    }
}
