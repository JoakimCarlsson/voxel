//! The destruction pass: the step's impacts become stress in the grids of the
//! bodies they hit and its holes carve the grids they reach, the energy a
//! collision loses crushes both bodies from where they touched, the cells
//! that fail break off and split the bodies into pieces, and the pieces
//! become bodies of their own.

use voxel_grid::{Color, VOXEL_SIZE_METERS};
use voxel_math::{Transform, Vec3, select_max, select_min};
use voxel_slot::Handle;

use super::structure::Touch;
use super::{Bodies, Body, Host, Kind, colliders};
use crate::runtime::Failure;

/// Physics steps after creation during which a body is treated as settling:
/// a body a game made takes no impact, and a piece none of the body it broke
/// off or of the pieces that broke off with it.
const SETTLE_STEPS: u64 = 8;

/// The share of the energy a collision loses that crushes the two bodies.
const CRUSH_SHARE: f32 = 1.0;

/// Kilograms the touching points of two bodies have to stop between them
/// for their collision to crush: the impulse of each over its closing
/// speed. Rubble weighs less, so what a crush breaks off is not crushed on
/// into crumbs, and the many small pieces of a blast cost no crush each.
const CRUSH_MASS: f32 = 300.0;

/// Kilograms the touching points of two bodies have to stop between them
/// for their collision to do any damage when neither is a body a game
/// made: what destruction broke off is not ground to dust by every knock
/// against the rest of the rubble.
const RUBBLE_MASS: f32 = 1000.0;

/// The share of the impulse of a collision that is taken back when what was
/// struck gave way with energy to spare.
const CARRY_ON: f32 = 0.9;

/// The share of the closing speed of a collision at which the rubble it
/// breaks off is thrown out sideways from where the bodies touched, so that
/// what is left has room to drive on into it.
const SCATTER: f32 = 0.3;

/// The fastest rubble is thrown out sideways, in metres a second.
const SCATTER_LIMIT: f32 = 7.0;

/// Dynamic voxel bodies a scene holds before it begins to spare itself
/// rubble: from here on a piece has to be larger to become a body.
const RUBBLE_EASE: usize = 500;

/// The fewest voxels of a piece that becomes a body while the scene holds no
/// more than [`RUBBLE_EASE`] dynamic bodies.
const CRUMB_CELLS: usize = 5;

/// The most voxels a piece may have and still be spared to keep the scene
/// from filling with rubble, however many bodies it holds: four cubic
/// metres.
const CRUMB_LIMIT: usize = 4000;

/// The fewest voxels of a piece that becomes a body in a scene of `bodies`
/// dynamic voxel bodies: [`CRUMB_CELLS`] up to [`RUBBLE_EASE`] of them, and
/// from there growing with the fourth power of their number up to
/// [`CRUMB_LIMIT`]. A collapse makes tens of thousands of pieces, most of
/// them too small to be told apart in it, and every one costs the solver
/// and the renderer as much as a slab: the more rubble there is, the less
/// finely what breaks is broken up, and the more of the small rubble is
/// dust.
fn crumb_cells(bodies: usize) -> usize {
    if bodies <= RUBBLE_EASE {
        return CRUMB_CELLS;
    }
    let over = bodies as f64 / RUBBLE_EASE as f64;
    ((CRUMB_CELLS as f64 * over.powi(4)) as usize).min(CRUMB_LIMIT)
}

/// Half cells from where a body is struck, along the way it is struck, that
/// are looked through for the material that takes the hit.
const STRUCK_HALF_CELLS: u16 = 16;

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

/// Passes between the one that starts the fracture of a body that gave way
/// as a structure and the one that applies it. Such a fracture cuts a body
/// through and through: the whole of it is searched for what came loose,
/// and the pieces are as large as buildings, so it is given longer and a
/// lane of its own, beside the fractures of what is merely hit. A held
/// structure takes the lane twice, to crack and then to let go, so this is
/// also how long its cracks show before it comes apart.
const SLOW_LATENCY: u64 = 24;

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

/// The energy a collision lost at one touching point that crushes one body:
/// from the point inwards along the direction, until it is used up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crush {
    /// Where the bodies touched, in world space.
    pub point: Vec3,
    /// The unit direction into the body along which the bodies closed.
    pub direction: Vec3,
    /// The energy to spend, in joules.
    pub energy: f32,
    /// The box of the other body, when it is a voxel body: its pose and its
    /// size in metres along its axes from its origin. Only the cells in the
    /// way of the box are crushed.
    pub against: Option<(Transform, Vec3)>,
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
    /// The fewest voxels of a piece that is to become a body; a smaller
    /// piece is pulverised.
    pub crumb: usize,
    /// Whether the fracture takes the slow lane, which is collected with
    /// [`Host::collect_fractures`] for that lane.
    pub slow: bool,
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
    /// Joules the collisions of the pass offered the grid to crush it.
    pub crush_offered: f32,
    /// Joules of them that found nothing left to break in their way.
    pub crush_passed: f32,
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
    /// The body of the source.
    pub source_body: Handle,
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
    /// The body of the source.
    source_body: Handle,
    /// The kind of group.
    group: Group,
    /// The index of the group.
    index: u32,
    /// How the piece is simulated.
    kind: Kind,
    /// The anchor layer of the source body.
    anchor_below: i32,
    /// How the piece is thrown out from where its source was struck.
    scatter: Option<Scatter>,
}

/// How the rubble of a struck body is thrown out.
#[derive(Clone, Copy)]
struct Scatter {
    /// Where the body was struck, in world space.
    from: Vec3,
    /// The unit direction the body was struck along.
    along: Vec3,
    /// Metres a second a piece is thrown out at, across that direction.
    speed: f32,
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
    /// The collisions that crushed the body.
    contacts: Vec<Contact>,
    /// Where the body was struck, in its own space: the points of the hits,
    /// each times its impulse, summed.
    struck: Vec3,
    /// The impulses of the hits, summed.
    struck_weight: f32,
    /// Whether the fracture of the body takes the slow lane: it is one of a
    /// structure that gave way.
    slow: bool,
}

impl Damage {
    /// The index of the stress field of the damage.
    pub(super) const fn slot(&self) -> u32 {
        self.slot
    }

    /// Sends the fracture of the body down the slow lane.
    pub(super) const fn take_slow_lane(&mut self) {
        self.slow = true;
    }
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
    /// Joules of the collision that crush the body; zero for a hit that
    /// crushes nothing.
    energy: f32,
    /// The box of the voxel body the crush is against: its pose and its size
    /// in metres; in the space of the body for a held hit.
    against: Option<(Transform, Vec3)>,
    /// The collision the hit is of, for a hit that crushes.
    contact: Option<Contact>,
}

/// A collision that crushes a body, kept to give the two shapes their speed
/// back when the body gives way.
#[derive(Clone, Copy)]
struct Contact {
    /// The first shape.
    first: ShapeRef,
    /// The second shape.
    second: ShapeRef,
    /// The contact normal in world space, from the first to the second.
    normal: Vec3,
    /// How fast the shapes closed.
    speed: f32,
    /// The impulse of the contact.
    impulse: f32,
    /// The share of the energy the collision lost that was offered to the
    /// body.
    share: f32,
    /// Joules the collision lost at the point.
    lost: f32,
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

/// The two physics bodies of an impact: the index and generation of the
/// rigid and of the static body of each shape.
type Pair = [(u32, u32); 4];

/// The two physics bodies of an impact.
const fn pair_of(impact: &Impact) -> Pair {
    [
        (impact.shape_a.rigid.index, impact.shape_a.rigid.generation),
        (impact.shape_a.fixed.index, impact.shape_a.fixed.generation),
        (impact.shape_b.rigid.index, impact.shape_b.rigid.generation),
        (impact.shape_b.fixed.index, impact.shape_b.fixed.generation),
    ]
}

/// What the touching points of two bodies stopped between them in a step.
#[derive(Clone, Copy, Default)]
struct Stopped {
    /// Joules the points lost: half the impulse of each times its closing
    /// speed.
    lost: f32,
    /// Kilograms the points stopped: the impulse of each over its closing
    /// speed.
    mass: f32,
}

impl Stopped {
    /// Counts one touching point.
    fn add(&mut self, impact: &Impact) {
        self.lost += 0.5 * impact.impulse * impact.closing_speed;
        self.mass += impact.impulse / select_max(impact.closing_speed, 1.0e-3);
    }
}

/// Whether an impact between two bodies is left out because one of them is
/// settling: a body a game made within [`SETTLE_STEPS`] takes no impact, and
/// a piece that young none of the body it broke off or of a piece as young
/// that broke off the same body, which it is made touching.
fn settling(bodies: &Bodies, first: Handle, second: Handle) -> bool {
    let young = |handle: Handle| {
        bodies
            .get(handle)
            .filter(|body| bodies.physics_step - body.created_step < SETTLE_STEPS)
    };
    match (young(first), young(second)) {
        (None, None) => false,
        (Some(piece), None) => !piece.fragment || piece.source == second,
        (None, Some(piece)) => !piece.fragment || piece.source == first,
        (Some(one), Some(other)) => {
            !one.fragment
                || !other.fragment
                || one.source == other.source
                || one.source == second
                || other.source == first
        }
    }
}

/// The damage a pass has gathered so far.
#[derive(Default)]
pub(super) struct Pass {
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
    pub(super) fn is_busy(&self, handle: Handle) -> bool {
        self.busy
            .get(handle.index as usize)
            .copied()
            .unwrap_or(false)
    }

    /// The damage of a body, made when the body has none yet; none for a
    /// handle the pass does not know.
    pub(super) fn damage_of(&mut self, handle: Handle) -> Option<&mut Damage> {
        let entry = self.indices.get_mut(handle.index as usize)?;
        let damages = &mut self.damages;
        let position = *entry.get_or_insert_with(|| {
            damages.push(Damage {
                body: handle,
                slot: u32::try_from(damages.len()).unwrap_or(u32::MAX),
                impulse: Vec3::ZERO,
                closing_speed: 0.0,
                contacts: Vec::new(),
                struck: Vec3::ZERO,
                struck_weight: 0.0,
                slow: false,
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
    /// Adds the stress of one hit to the body it hit, and notes the crush
    /// its energy pays for. A hit on a body whose fracture is being worked
    /// out is held, where it struck the body, for the pass after that
    /// fracture is applied, up to [`HELD_LIMIT`] of them.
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
                let into = pose.inverse_orthonormal();
                self.held_hits.push(HeldHit {
                    body: handle,
                    hit: Hit {
                        world: inverse * (hit.world - pose.origin),
                        direction: inverse * hit.direction,
                        closing_speed: hit.closing_speed,
                        energy: hit.energy,
                        against: hit
                            .against
                            .map(|(other, size)| (into.compose(&other), size)),
                        contact: hit.contact,
                    },
                    impulse,
                });
            }
            return Ok(());
        }
        let pose = host.pose(&body).transform;
        let Some(found) = pass.damage_of(handle) else {
            return Ok(());
        };
        found.impulse += hit.direction * impulse;
        found.closing_speed = select_max(found.closing_speed, hit.closing_speed);
        found.struck += (pose.basis.transposed() * (hit.world - pose.origin)) * impulse;
        found.struck_weight += impulse;
        let slot = found.slot;
        if let Some(contact) = hit.contact.filter(|_| hit.energy > 0.0) {
            found.contacts.push(contact);
        }
        let params = ImpactParams {
            radius: settings.maximum_damage_radius,
            falloff_radius: settings.stress_falloff_radius,
            fixed_step_seconds: host.fixed_step_seconds(),
        };
        host.add_damage(slot, body.grid, &pose, hit.world, impulse, &params)?;
        if hit.energy <= 0.0 {
            return Ok(());
        }
        host.add_crush(
            slot,
            body.grid,
            &pose,
            &Crush {
                point: hit.world,
                direction: hit.direction,
                energy: hit.energy,
                against: hit.against,
            },
        )
    }

    /// The box of the grid of a voxel body: its pose and its size in metres
    /// along its axes; none for no voxel body.
    fn box_of<H: Host>(&self, host: &mut H, handle: Handle) -> Option<(Transform, Vec3)> {
        let body = *self.get(handle)?;
        let dims = host.grid_view(body.grid)?.dims;
        let size = Vec3::new(dims.x as f32, dims.y as f32, dims.z as f32) * VOXEL_SIZE_METERS;
        Some((host.pose(&body).transform, size))
    }

    /// The strength of the material of a body where a hit strikes it, and
    /// where that is in world space: the first cell with mass from the point
    /// of the hit along its direction, within [`STRUCK_HALF_CELLS`] half
    /// cells; a point up to a cell outside the grid is taken at its edge.
    /// Infinite, at the point of the hit, for no body and where no cell is
    /// found, as for a material that never breaks.
    fn struck<H: Host>(&self, host: &mut H, handle: Handle, hit: &Hit) -> (f32, Vec3) {
        let nothing = (f32::INFINITY, hit.world);
        let Some(&body) = self.get(handle) else {
            return nothing;
        };
        let pose = host.pose(&body).transform;
        let inverse = pose.basis.transposed();
        let local = inverse * (hit.world - pose.origin);
        let along = inverse * hit.direction;
        let Some(view) = host.grid_view(body.grid) else {
            return nothing;
        };
        let dims = [view.dims.x, view.dims.y, view.dims.z];
        for step in 0..=STRUCK_HALF_CELLS {
            let reached = local + along * (f32::from(step) * 0.5 * VOXEL_SIZE_METERS);
            let at = reached / VOXEL_SIZE_METERS;
            let cell = [at.x.floor(), at.y.floor(), at.z.floor()];
            if (0..3).any(|axis| cell[axis] < -1.0 || cell[axis] > dims[axis] as f32) {
                continue;
            }
            let cell = [0, 1, 2].map(|axis| {
                (select_max(cell[axis], 0.0) as usize).min(dims[axis].saturating_sub(1) as usize)
            });
            let index = cell[0] + dims[0] as usize * (cell[1] + dims[1] as usize * cell[2]);
            let material = view.cells.get(index).copied().unwrap_or(0);
            if let Some(entry) = view
                .palette
                .get(usize::from(material))
                .filter(|entry| material != 0 && entry.density > 0.0)
            {
                return (entry.strength, pose.transform_point(reached));
            }
        }
        nothing
    }

    /// Applies the fractures that are due, collects and starts the work on
    /// the structures of the held bodies, then turns this step's impacts,
    /// blows and holes and the breaks of the structures into damage and
    /// starts the fractures of the bodies they damaged.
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
        for slow in [true, false] {
            self.apply_flights(host, slow)?;
        }
        let settings = host.settings();
        if !settings.enabled {
            return Ok(());
        }
        self.settle_structures(host);
        let impacts = host.impacts(settings.minimum_impact_speed);
        let blows = host.take_blows();
        let holes = host.take_holes();
        if impacts.is_empty()
            && blows.is_empty()
            && holes.is_empty()
            && self.held_hits.is_empty()
            && self.held_holes.is_empty()
            && !self.structure_breaks_wait()
        {
            return Ok(());
        }
        let outcome = self.destroy(host, &impacts, (&blows, &holes), &settings);
        host.end_pass();
        outcome
    }

    /// Applies the fractures of one lane that are due, the earliest first.
    fn apply_flights<H: Host>(&mut self, host: &mut H, slow: bool) -> Result<(), Failure> {
        loop {
            let lane = if slow {
                &mut self.slow_flights
            } else {
                &mut self.flights
            };
            if lane
                .front()
                .is_none_or(|flight| flight.due > self.physics_step)
            {
                return Ok(());
            }
            let Some(flight) = lane.pop_front() else {
                return Ok(());
            };
            host.collect_fractures(slow);
            for damage in &flight.damages {
                self.fracture(host, damage)?;
            }
        }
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
                energy: 0.0,
                against: None,
                contact: None,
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
    ///
    /// Only the strongest impacts are turned into damage, and each of those
    /// stands for all the energy its two bodies lost at every point they
    /// touched, so none of the weight of a landing is left out.
    ///
    /// An impact also crushes: the energy the collision lost at the point,
    /// half its impulse times its closing speed, is shared between the two
    /// bodies by how easily the material each is struck in gives way, one
    /// over its strength, so the weaker takes the most and what never breaks
    /// takes none. Two bodies whose points stop less than [`CRUSH_MASS`]
    /// between them crush nothing. The body with the larger box is crushed
    /// only where the box of the smaller is in its way, and is given the
    /// contacts to hand back their speed should it give way; the smaller is
    /// crushed from the contact as far as its share reaches.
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
        for flight in self.flights.iter().chain(&self.slow_flights) {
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
                energy: held.hit.energy,
                against: held
                    .hit
                    .against
                    .map(|(other, size)| (pose.compose(&other), size)),
                contact: held.hit.contact,
            };
            self.accumulate(host, &mut pass, held.body, &hit, held.impulse, settings)?;
        }
        let mut strongest: Vec<&Impact> = impacts
            .iter()
            .filter(|impact| impact.closing_speed >= settings.minimum_impact_speed)
            .collect();
        let mut whole: std::collections::BTreeMap<Pair, Stopped> =
            std::collections::BTreeMap::new();
        for impact in &strongest {
            whole.entry(pair_of(impact)).or_default().add(impact);
        }
        if strongest.len() > IMPACT_LIMIT {
            strongest.sort_by(|a, b| b.impulse.total_cmp(&a.impulse));
            strongest.truncate(IMPACT_LIMIT);
        }
        let mut kept: std::collections::BTreeMap<Pair, Stopped> = std::collections::BTreeMap::new();
        for impact in &strongest {
            kept.entry(pair_of(impact)).or_default().add(impact);
        }
        let mut touches: Vec<Touch> = Vec::new();
        for &impact in &strongest {
            let first = owners.body_of(self, &impact.shape_a);
            let second = owners.body_of(self, &impact.shape_b);
            if settling(self, first, second) {
                continue;
            }
            self.outcome.stats.impacts += 1;
            let offset = VOXEL_SIZE_METERS * 0.25;
            let boxes = [self.box_of(host, first), self.box_of(host, second)];
            let room = boxes
                .map(|found| found.map_or(f32::INFINITY, |(_, size)| size.x * size.y * size.z));
            let mut toward = Hit {
                world: impact.point - impact.normal * offset,
                direction: -impact.normal,
                closing_speed: impact.closing_speed,
                energy: 0.0,
                against: boxes[1].filter(|_| room[1] < room[0]),
                contact: None,
            };
            let mut away = Hit {
                world: impact.point + impact.normal * offset,
                direction: impact.normal,
                closing_speed: impact.closing_speed,
                energy: 0.0,
                against: boxes[0].filter(|_| room[0] < room[1]),
                contact: None,
            };
            let pair = pair_of(impact);
            let all = whole.get(&pair).copied().unwrap_or_default();
            let part = kept.get(&pair).copied().unwrap_or_default();
            let stands_for = if part.lost > 0.0 {
                all.lost / part.lost
            } else {
                1.0
            };
            let lost = 0.5 * impact.impulse * impact.closing_speed * CRUSH_SHARE * stands_for;
            let struck = [
                self.struck(host, first, &toward),
                self.struck(host, second, &away),
            ];
            toward.world = struck[0].1;
            away.world = struck[1].1;
            let give = [1.0 / struck[0].0, 1.0 / struck[1].0];
            let heavy = all.mass >= CRUSH_MASS;
            let rubble = [first, second].iter().all(|&handle| {
                self.table
                    .get(handle)
                    .is_none_or(|body| body.kind != Kind::Dynamic || body.fragment)
            });
            if rubble && all.mass < RUBBLE_MASS {
                continue;
            }
            if heavy && lost > 0.0 && give[0] + give[1] > 0.0 {
                let shares = [0, 1].map(|side| give[side] / (give[0] + give[1]));
                let contact = |share: f32| Contact {
                    first: impact.shape_a,
                    second: impact.shape_b,
                    normal: impact.normal,
                    speed: impact.closing_speed,
                    impulse: impact.impulse * stands_for,
                    share,
                    lost,
                };
                toward.energy = lost * shares[0];
                toward.contact = Some(contact(shares[0]));
                away.energy = lost * shares[1];
                away.contact = Some(contact(shares[1]));
            }
            for (side, body) in [first, second].into_iter().enumerate() {
                touches.push(Touch {
                    body,
                    point: impact.point,
                    speed: impact.closing_speed,
                    mass: all.mass,
                    room: room[side],
                });
            }
            self.accumulate(host, &mut pass, first, &toward, impact.impulse, settings)?;
            self.accumulate(host, &mut pass, second, &away, impact.impulse, settings)?;
        }
        self.start_landings(host, &pass, &touches);
        self.strike(host, blows, &mut pass, settings)?;
        self.carve(host, holes, &mut pass)?;
        let damaged: Vec<Handle> = pass.damages.iter().map(|damage| damage.body).collect();
        for handle in damaged {
            self.watch_structure(host, handle);
        }
        self.break_structures(host, &mut pass)?;
        let mut damages = pass.damages;
        if damages.is_empty() {
            return Ok(());
        }
        damages.sort_by_key(|item| item.body.index);
        let dynamic = self
            .table
            .handles()
            .iter()
            .filter(|&&handle| {
                self.table
                    .get(handle)
                    .is_some_and(|body| body.kind == Kind::Dynamic)
            })
            .count();
        let crumb = crumb_cells(dynamic);
        let wanted: Vec<Analysis> = damages
            .iter()
            .filter_map(|damage| {
                let body = *self.table.get(damage.body)?;
                Some(Analysis {
                    slot: damage.slot,
                    body,
                    crumb,
                    slow: damage.slow,
                })
            })
            .collect();
        host.start_fractures(&wanted);
        let (slow, quick): (Vec<Damage>, Vec<Damage>) =
            damages.into_iter().partition(|damage| damage.slow);
        if !quick.is_empty() {
            self.flights.push_back(Flight {
                due: self.physics_step + LATENCY,
                damages: quick,
            });
        }
        if !slow.is_empty() {
            self.slow_flights.push_back(Flight {
                due: self.physics_step + SLOW_LATENCY,
                damages: slow,
            });
        }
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
        outcome?;
        self.structure_changed(handle);
        if summary.crush_passed > 0.0 && summary.crush_offered > 0.0 {
            let passed = select_min(summary.crush_passed / summary.crush_offered, 1.0);
            let same = |one: &Contact, other: &Contact| {
                (
                    one.first.rigid,
                    one.first.fixed,
                    one.second.rigid,
                    one.second.fixed,
                ) == (
                    other.first.rigid,
                    other.first.fixed,
                    other.second.rigid,
                    other.second.fixed,
                )
            };
            for contact in &damage.contacts {
                let together: f32 = damage
                    .contacts
                    .iter()
                    .filter(|other| same(contact, other))
                    .map(|other| other.lost)
                    .sum();
                if together <= 0.0 {
                    continue;
                }
                let weight = contact.lost / together;
                let kept = contact.share * passed * CARRY_ON;
                host.carry_on(
                    &contact.first,
                    &contact.second,
                    contact.normal,
                    (contact.impulse * kept, contact.speed * weight * kept),
                );
            }
        }
        Ok(())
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
                source_body: handle,
                group: Group::Solid,
                index,
                kind,
                anchor_below: body.anchor_below,
                scatter: None,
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
        let thrown = select_min(damage.closing_speed * SCATTER, SCATTER_LIMIT);
        let scatter =
            (damage.struck_weight > 0.0 && released_impulse > 0.0 && thrown > 0.0).then(|| {
                Scatter {
                    from: transform.transform_point(damage.struck / damage.struck_weight),
                    along: damage.impulse / released_impulse,
                    speed: thrown,
                }
            });
        for index in 0..summary.failed_count {
            let spec = PieceSpec {
                source,
                source_body: handle,
                group: Group::Failed,
                index,
                kind: Kind::Dynamic,
                anchor_below: -1,
                scatter,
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
    /// A piece with a scatter is also thrown out from where its source was
    /// struck, across the direction it was struck along. A piece that is
    /// still held in place has its structure watched from then on.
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
            source_body,
            index,
            kind,
            anchor_below,
            scatter,
        } = *spec;
        let component = host.component(group, index);
        let thrown = scatter.map_or(Vec3::ZERO, |scatter| {
            let middle = source_transform.transform_point(
                Vec3::new(
                    (component.min[0] + component.max[0] + 1) as f32,
                    (component.min[1] + component.max[1] + 1) as f32,
                    (component.min[2] + component.max[2] + 1) as f32,
                ) * (0.5 * VOXEL_SIZE_METERS),
            );
            let away = middle - scatter.from;
            let across = away - scatter.along * away.dot(scatter.along);
            let length = across.length();
            if length > 1.0e-3 {
                across * (scatter.speed / length)
            } else {
                Vec3::ZERO
            }
        });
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
            source: source_body,
        });
        let spin = if kind == Kind::Dynamic && component.mass < SPIN_MASS_LIMIT {
            let seed = (self.physics_step << 32) ^ u64::from(handle.index);
            scattered_axis(seed) * SPIN_KICK
        } else {
            Vec3::ZERO
        };
        let piece = Piece {
            source,
            source_body,
            group,
            index,
            kind,
            anchor_below: anchor_below - i32::try_from(component.min[1]).unwrap_or(0),
            transform,
            motion: Motion {
                linear: motion.linear + thrown,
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
        self.watch_structure(host, handle);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A body made at a step, by a game or as a piece of `source`.
    fn body(created_step: u64, source: Option<Handle>) -> Body {
        Body {
            grid: Handle::default(),
            rigid: Handle::default(),
            fixed: Handle::default(),
            kind: Kind::Dynamic,
            anchor_below: -1,
            anchor_sides: false,
            collider_version: 0,
            created_step,
            fragment: source.is_some(),
            source: source.unwrap_or_default(),
        }
    }

    /// A scene with little rubble makes a body of every piece of five
    /// voxels, and one with more asks for larger and larger pieces, up to a
    /// limit.
    #[test]
    fn the_more_rubble_the_larger_the_least_piece() {
        assert_eq!(crumb_cells(0), CRUMB_CELLS);
        assert_eq!(crumb_cells(RUBBLE_EASE), CRUMB_CELLS);
        let sizes: Vec<usize> = [600, 1000, 1500, 2500, 100_000]
            .into_iter()
            .map(crumb_cells)
            .collect();
        assert!(sizes[0] > CRUMB_CELLS);
        assert!(sizes.windows(2).all(|pair| pair[0] <= pair[1]), "{sizes:?}");
        assert_eq!(sizes[4], CRUMB_LIMIT);
    }

    /// A new piece ignores the body it broke off and the pieces that broke
    /// off with it, and takes the impacts of everything else at once; a new
    /// body a game made ignores every impact.
    #[test]
    fn a_new_piece_ignores_only_what_it_broke_off() {
        let mut bodies = Bodies::new();
        bodies.physics_step = 100;
        let source = bodies.insert(body(0, None));
        let stranger = bodies.insert(body(0, None));
        let piece = bodies.insert(body(98, Some(source)));
        let sibling = bodies.insert(body(98, Some(source)));
        let other_piece = bodies.insert(body(98, Some(stranger)));
        let old_piece = bodies.insert(body(50, Some(source)));
        let placed = bodies.insert(body(98, None));
        let ground = Handle::default();
        assert!(settling(&bodies, piece, source));
        assert!(settling(&bodies, source, piece));
        assert!(settling(&bodies, piece, sibling));
        assert!(!settling(&bodies, piece, stranger));
        assert!(!settling(&bodies, piece, other_piece));
        assert!(!settling(&bodies, piece, old_piece));
        assert!(!settling(&bodies, piece, ground));
        assert!(!settling(&bodies, ground, piece));
        assert!(!settling(&bodies, old_piece, source));
        assert!(settling(&bodies, placed, ground));
        assert!(settling(&bodies, stranger, placed));
        assert!(!settling(&bodies, source, stranger));
    }
}
