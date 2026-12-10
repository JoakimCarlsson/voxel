//! What a step does to the cells of a grid before any of them is taken out:
//! the stress impacts leave, the cells holes carve and the cells the energy
//! of a collision crushes.
//!
//! Stress and holes break a ragged ball out of the grid rather than a smooth
//! one: the distance of a cell from the middle is warped by a fixed wobble of
//! its direction and its place, so an edge looks rough and is the same every
//! time. The cells within [`RIM_METERS`] of the edge are pulverised, and only
//! what lies deeper comes away as debris. What a crush takes comes away as
//! debris, which the fracture cracks into rubble.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use voxel_math::{Transform, Vec3, select_max, select_min};

use crate::bands::{material_hardness, material_type};
use crate::fracture::CellBits;
use crate::grid::{Coord, Grid, VOXEL_SIZE_METERS};
use crate::spread::{Alone, Spread, gather};
use crate::structure::Severance;

/// Metres from the edge of what breaks within which a cell is pulverised
/// instead of coming away as debris.
pub const RIM_METERS: f32 = 0.185;

/// The widest a hole may be, in metres from its middle.
pub const MAXIMUM_HOLE_RADIUS: f32 = 5.0;

/// The most the wobble stretches a distance by, as a share of it.
const WOBBLE: f32 = 0.2 / 0.75;

/// The furthest a crush eats from where the bodies touched, in metres.
pub const MAXIMUM_CRUSH_REACH: f32 = 6.0;

/// How much a distance across the way the bodies closed counts for a crush,
/// as a share of the same distance along it: a crush eats four times as wide
/// as deep, so the touching points of a face crush a layer off it.
const CRUSH_FLATTENING: f32 = 0.25;

/// Cells from where the bodies touched within which a crush starts: further
/// out it takes only cells that touch a cell already taken.
const CRUSH_SEED_CELLS: f32 = 1.5;

/// Joules of what a crush could not spend that the next crush of the grid
/// may spend, a few cells' worth: the rest is lost.
const CRUSH_SPARE_JOULES: f32 = 8000.0;

/// Metres around the box of the other body a crush still takes cells in the
/// way of, at the middle of what the grain of the edge adds and takes.
const CRUSH_MARGIN: f32 = 0.25;

/// Metres the grain of the edge of a crush moves it by, either way.
const CRUSH_GRAIN: f32 = 0.12;

/// Metres along the way the bodies closed, from where they touched, that a
/// crush against a body eats into: what a body breaks through at once. What
/// lies deeper is struck when the body, given its speed back, gets there.
const CRUSH_PUNCH: f32 = 0.6;

/// Metres in from the edge of the way of the other body within which what a
/// crush takes is pulverised: the rubble of what a body breaks through has
/// room to fall and does not wedge in the hole it came out of.
const CRUSH_RIM: f32 = 0.2;

/// The share of the strength of a material times the volume of a cell that
/// crushing the cell costs: what gives way under a blow does so well before
/// all of it has been stressed to failure.
const CRUSH_COST: f32 = 0.4;

/// How much wider than the ball that fits inside the box of the other body,
/// grown by the margin, its way is: between that ball and the box itself,
/// so a boulder breaks a round hole and a slab loses only its corners.
const CRUSH_ROUNDING: f32 = 1.15;

/// How an impact spreads over a grid.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct ImpactParams {
    /// The distance from the impact beyond which a cell takes no stress.
    pub radius: f32,
    /// The distance over which stress falls to a quarter.
    pub falloff_radius: f32,
    /// The length of the physics step the impulse was applied over.
    pub fixed_step_seconds: f32,
}

/// A hole to carve out of the grids it reaches: a ragged ball that removes
/// soft materials throughout, harder ones only nearer its middle and the
/// hardest nowhere. [`crate::material_hardness`] gives the class of a
/// material.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Hole {
    /// The middle of the hole in world space.
    pub point: Vec3,
    /// Metres from the middle within which materials of class 0 are removed;
    /// at most [`MAXIMUM_HOLE_RADIUS`].
    pub soft_radius: f32,
    /// Metres within which materials of class 1 are removed as well; at most
    /// the soft radius.
    pub medium_radius: f32,
    /// Metres within which materials of class 2 are removed as well; at most
    /// the medium radius.
    pub hard_radius: f32,
}

impl Hole {
    /// The radii brought into order: none negative, the soft one at most
    /// [`MAXIMUM_HOLE_RADIUS`], and each harder one at most the one before.
    fn radii(&self) -> [f32; 3] {
        let soft = self.soft_radius.clamp(0.0, MAXIMUM_HOLE_RADIUS);
        let medium = self.medium_radius.clamp(0.0, soft);
        let hard = self.hard_radius.clamp(0.0, medium);
        [soft, medium, hard]
    }
}

/// The energy a collision lost at one touching point, spent crushing the
/// cells of one of the two grids: from where they touched inwards along the
/// way the bodies closed, until it is used up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crush {
    /// Where the bodies touched, in world space.
    pub point: Vec3,
    /// The unit direction into the grid along which the bodies closed, in
    /// world space.
    pub direction: Vec3,
    /// The energy to spend, in joules. A cell takes two fifths of the
    /// strength of its material times its volume.
    pub energy: f32,
    /// The box of the other body: its pose and its size in metres along its
    /// axes from its origin. Only the cells in the way of the box, were it
    /// to move on along the direction, are crushed; none bounds nothing.
    pub against: Option<(Transform, Vec3)>,
}

/// A crush in the frame of the grid it is taken out of.
struct Press {
    /// Where the bodies touched, in metres.
    local: Vec3,
    /// The unit direction along which the bodies closed.
    along: Vec3,
    /// The way of the other body, when its box is known.
    way: Option<Way>,
}

/// The box of the other body of a crush, to tell the cells in its way.
struct Way {
    /// Takes a point of the frame of the grid to the frame of the box.
    into: Transform,
    /// The direction along which the bodies closed, in the frame of the box.
    along: Vec3,
    /// The size of the box in metres, from its origin.
    size: Vec3,
}

impl Way {
    /// Whether the line through `center`, a point of the frame of the grid,
    /// along the way the bodies closed passes through the rounded box: the
    /// ball that fits in the box grown by `margin` metres, stretched like
    /// the box and [`CRUSH_ROUNDING`] times as wide, with the ragged edge of
    /// everything that breaks.
    fn holds(&self, center: Vec3, margin: f32) -> bool {
        let half = self.size * 0.5;
        let from = self.into.transform_point(center) - half;
        let reach = [half.x, half.y, half.z].map(|axis| (axis + margin) * CRUSH_ROUNDING);
        if reach.iter().any(|axis| *axis <= 0.0) {
            return false;
        }
        let scaled = |vector: Vec3| {
            Vec3::new(
                vector.x / reach[0],
                vector.y / reach[1],
                vector.z / reach[2],
            )
        };
        let (from, along) = (scaled(from), scaled(self.along));
        let length = along.dot(along);
        if length <= 0.0 {
            return false;
        }
        let across = from - along * (from.dot(along) / length);
        let cells = 2.0 / VOXEL_SIZE_METERS;
        ragged_distance(across * cells) <= cells * VOXEL_SIZE_METERS
    }
}

impl Press {
    /// What becomes of a cell the crush takes: debris, or dust within
    /// [`CRUSH_RIM`] of the edge of the way of the other body.
    fn leaves(&self, coord: Coord) -> Carved {
        let inside = self
            .way
            .as_ref()
            .is_none_or(|way| way.holds(center_of(coord), CRUSH_MARGIN - CRUSH_GRAIN - CRUSH_RIM));
        if inside { Carved::Debris } else { Carved::Dust }
    }
}

/// The middle of a cell in the frame of its grid, in metres.
fn center_of(coord: Coord) -> Vec3 {
    Vec3::new(
        (coord.x as f32 + 0.5) * VOXEL_SIZE_METERS,
        (coord.y as f32 + 0.5) * VOXEL_SIZE_METERS,
        (coord.z as f32 + 0.5) * VOXEL_SIZE_METERS,
    )
}

/// What the crushes of a step came to in one grid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crushed {
    /// Joules the collisions offered the grid.
    pub offered: f32,
    /// Joules of them that found nothing left to break: every cell the
    /// crush could reach was taken, with energy to spare. What struck the
    /// grid there has gone through it.
    pub passed: f32,
}

/// What a hole did to a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Carved {
    /// No hole removed the cell.
    No,
    /// A hole removed the cell and pulverised it.
    Dust,
    /// A hole removed the cell, which comes away as debris.
    Debris,
}

/// What a step did to one cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mark {
    /// The stress the impacts left in the cell.
    pub(crate) stress: f32,
    /// The stress the impacts would have left had each been
    /// [`RIM_METERS`] further away: a cell that fails under it lies deeper
    /// than the rim.
    pub(crate) core: f32,
    /// What the holes did to the cell.
    pub(crate) carved: Carved,
}

/// One impact on a grid, kept until the stress it leaves is asked for.
#[derive(Clone, Copy, Debug)]
struct Impact {
    /// Where it struck, in the frame of the grid.
    local: Vec3,
    /// The stress it leaves in a cell at its very point, which no cell
    /// exceeds.
    peak: f32,
    /// The distance beyond which a cell takes no stress.
    radius: f32,
    /// The distance over which stress falls to a quarter.
    falloff: f32,
}

/// The stress and the holes of one grid during a step.
///
/// A hole lists the cells it removes when it is added. An impact is only
/// noted: most impacts of a step are too weak to break anything, and the
/// stress of the impacts is worked out, cell by cell, only when the peaks of
/// them all together reach the strength of the weakest material of the
/// grid. A field therefore costs the cells its holes reached and, when
/// something can break, the cells its impacts reached, however large the
/// grid is and however far apart the impacts land.
#[derive(Clone, Debug)]
pub struct Damage {
    /// The cells the holes and crushes removed, by key, with what became of
    /// each: hole after hole, the cells of one hole in grid order. A cell is
    /// listed once, as the first hole that reached it has it.
    carved: Vec<(u32, Carved)>,
    /// How many holes and crushes listed cells.
    holes: u32,
    /// Joules the crushes so far could not spend, each less than their next
    /// cell took, which the next crush of the grid spends with its own.
    spare_energy: f32,
    /// What the crushes came to so far.
    crushed: Crushed,
    /// The impacts.
    impacts: Vec<Impact>,
    /// The sum of the peaks of the impacts, which the stress of no cell
    /// exceeds.
    peak: f32,
    /// The cells a hole has listed, so that a cell many holes reach is
    /// listed once, as the first hole has it: the thousands of holes of a
    /// blast overlap, and each would otherwise list the cells again.
    taken: CellBits,
    /// What structures gave way at, yet to be turned into cells by
    /// [`Damage::sever`].
    severances: Vec<Severance>,
}

/// The key of a cell: its coordinates packed so that keys are in grid order,
/// x fastest, then y, then z. An axis of a grid has at most 512 cells.
const fn key(coord: Coord) -> u32 {
    (coord.z << 20) | (coord.y << 10) | coord.x
}

/// The cell of a key.
const fn cell(key: u32) -> Coord {
    Coord {
        x: key & 1023,
        y: (key >> 10) & 1023,
        z: key >> 20,
    }
}

/// A wave of the shape of a sine, of period one and height one, within a
/// thousandth of it: `wave(x)` is about `sin(2 * PI * x)`.
///
/// It is two parabolas, with no call into a mathematics library, so it costs
/// a few multiplications and gives the same bits on every machine. The
/// ragged edge needs a wobble, not a true sine.
fn wave(turns: f32) -> f32 {
    let nearest = (turns + 0.5_f32.copysign(turns)) as i32 as f32;
    let within = turns - nearest;
    let rough = 8.0 * within - 16.0 * within * within.abs();
    0.225 * (rough * rough.abs() - rough) + rough
}

/// One over a full turn in radians.
const PER_TURN: f32 = 1.0 / std::f32::consts::TAU;

/// The distance of a cell from the middle of what breaks, warped so that the
/// edge is ragged. `offset` is the way from the middle to the cell in cells.
///
/// The direction of the cell stretches or shrinks the distance by up to
/// [`WOBBLE`] in broad lobes, and the place of the cell moves it by a few
/// centimetres from one cell to the next. Neither is random, so the same hit
/// leaves the same edge.
pub(crate) fn ragged_distance(offset: Vec3) -> f32 {
    let length = offset.length();
    if length <= 0.0 {
        return 0.0;
    }
    let toward = offset * (PER_TURN / length);
    let rise = wave(toward.y * 4.0 + 0.25);
    let broad = wave(toward.x * 3.0) * rise * wave(toward.z * 2.5);
    let fine = wave(toward.x * 9.0) * rise * wave(toward.z * 7.0);
    let scale = 1.0 + (0.1 * broad + 0.1 * fine.signum() * fine.abs().sqrt()) / 0.75;
    let grain = wave((offset.x * 0.65 + offset.y * 0.81 + offset.z * 1.49) * PER_TURN);
    let inset = (grain * 0.49 + 0.5).sqrt() * 0.05;
    select_max(length * VOXEL_SIZE_METERS + 0.035 - inset, 0.0) / scale
}

/// The first and last cell along one axis of a ball of `reach` metres about
/// `center`, in a grid of `extent` cells along that axis; the first is above
/// the last when the ball misses the grid.
fn span(center: f32, reach: f32, extent: u32) -> (i32, i32) {
    let size = VOXEL_SIZE_METERS;
    let low = ((center - reach) / size).floor() as i32;
    let high = ((center + reach) / size).floor() as i32;
    (low.max(0), high.min(extent as i32 - 1))
}

/// The first and last cell on every axis of a box of cells.
type Bounds = ([i32; 3], [i32; 3]);

/// The first and last cell on every axis of the box an impact can reach in a
/// grid; none when it misses the grid.
fn reach_of(grid: &Grid, impact: &Impact) -> Option<Bounds> {
    let dims = grid.dims();
    let reach = impact.radius * (1.0 + WOBBLE) + VOXEL_SIZE_METERS;
    let (min_x, max_x) = span(impact.local.x, reach, dims.x);
    let (min_y, max_y) = span(impact.local.y, reach, dims.y);
    let (min_z, max_z) = span(impact.local.z, reach, dims.z);
    (min_x <= max_x && min_y <= max_y && min_z <= max_z)
        .then_some(([min_x, min_y, min_z], [max_x, max_y, max_z]))
}

impl Impact {
    /// The stress the impact leaves in a cell at a ragged distance.
    fn stress_at(&self, distance: f32) -> f32 {
        if distance > self.radius {
            return 0.0;
        }
        let ratio = distance / self.falloff;
        self.peak / (1.0 + ratio * ratio)
    }

    /// The most stress the impact can leave in a cell whose centre is
    /// `cells` cells from it, whatever its direction: the stress at the least
    /// ragged distance such a cell can have.
    fn most_stress(&self, cells: f32) -> f32 {
        let nearest = select_max(cells * VOXEL_SIZE_METERS - 0.015, 0.0) / (1.0 + WOBBLE);
        self.stress_at(nearest)
    }
}

/// Hands `visit` every breakable solid cell of `bounds` whose centre is near
/// enough to an impact to take stress from it, in grid order, with the
/// strength of its material and the way from the impact to it in cells.
fn reached(
    grid: &Grid,
    impact: &Impact,
    (low, high): Bounds,
    visit: &mut impl FnMut(Coord, f32, Vec3),
) {
    let size = VOXEL_SIZE_METERS;
    let local = impact.local;
    let furthest = (impact.radius * (1.0 + WOBBLE) + 0.015) / size;
    let furthest_squared = furthest * furthest;
    let cells = grid.cells();
    let palette = grid.palette();
    for z in low[2]..=high[2] {
        for y in low[1]..=high[1] {
            for x in low[0]..=high[0] {
                let coord = Coord {
                    x: x as u32,
                    y: y as u32,
                    z: z as u32,
                };
                let material = cells.get(grid.index_of(coord)).copied().unwrap_or(0);
                if material == 0 {
                    continue;
                }
                let offset = Vec3::new(
                    (x as f32 + 0.5) * size - local.x,
                    (y as f32 + 0.5) * size - local.y,
                    (z as f32 + 0.5) * size - local.z,
                ) / size;
                if offset.dot(offset) > furthest_squared {
                    continue;
                }
                let strength = palette
                    .get(usize::from(material))
                    .map_or(f32::INFINITY, |entry| entry.strength);
                if strength.is_finite() {
                    visit(coord, strength, offset);
                }
            }
        }
    }
}

/// Most cells of the box around the impacts of a group for which their
/// stress is summed in a buffer of the box; a wider box is summed by cell
/// key.
const DENSE_CELLS: usize = 1 << 16;

/// Most impacts of a field that are told apart into groups; more are taken
/// as one group.
const GROUPED_IMPACTS: usize = 256;

/// How much above the stress a cell can take at most its bound is held, so
/// that rounding never drops a cell that fails.
const BOUND_SLACK: f32 = 1.001;

/// What the impacts of a group leave in one cell of their box.
#[derive(Clone, Copy, Default)]
struct Sum {
    /// The most stress the impacts can leave in the cell together.
    bound: f32,
    /// The stress they leave.
    stress: f32,
    /// The stress they would leave from [`RIM_METERS`] further away.
    core: f32,
}

/// Appends to `found` the cells that can fail under the impacts of a group,
/// by key in ascending order, each with its stress and its stress from
/// [`RIM_METERS`] further away. The impacts of a group reach no cell an
/// impact outside it reaches.
///
/// The boxes of the group are those [`narrowed`] left.
///
/// The ragged distance of a cell costs several sines, so it is worked out
/// only for the cells whose stress could reach the strength of their
/// material: the most stress every impact can leave in each cell is summed
/// first, from the plain distance, and a cell that this bound says cannot
/// fail is left out.
fn group_stress(grid: &Grid, group: &[(Impact, Bounds)], found: &mut Vec<(u32, f32, f32)>) {
    let Some((low, high)) =
        group
            .iter()
            .map(|&(_, bounds)| bounds)
            .reduce(|(low, high), (first, last)| {
                (
                    [0, 1, 2].map(|axis| low[axis].min(first[axis])),
                    [0, 1, 2].map(|axis| high[axis].max(last[axis])),
                )
            })
    else {
        return;
    };
    let extent = [0, 1, 2].map(|axis| (high[axis] - low[axis] + 1) as usize);
    if extent[0] * extent[1] * extent[2] > DENSE_CELLS {
        let mut sums: HashMap<u32, (f32, f32)> = HashMap::new();
        for &(impact, bounds) in group {
            reached(grid, &impact, bounds, &mut |coord, _, offset| {
                let distance = ragged_distance(offset);
                if distance <= impact.radius {
                    let sum = sums.entry(key(coord)).or_insert((0.0, 0.0));
                    sum.0 += impact.stress_at(distance);
                    sum.1 += impact.stress_at(distance + RIM_METERS);
                }
            });
        }
        let from = found.len();
        found.extend(
            sums.into_iter()
                .map(|(key, (stress, core))| (key, stress, core)),
        );
        found[from..].sort_unstable_by_key(|&(key, _, _)| key);
        return;
    }
    let mut sums = vec![Sum::default(); extent[0] * extent[1] * extent[2]];
    let place = |coord: Coord| {
        (coord.x as usize - low[0] as usize)
            + extent[0]
                * ((coord.y as usize - low[1] as usize)
                    + extent[1] * (coord.z as usize - low[2] as usize))
    };
    for &(impact, bounds) in group {
        reached(grid, &impact, bounds, &mut |coord, _, offset| {
            if let Some(sum) = sums.get_mut(place(coord)) {
                sum.bound += impact.most_stress(offset.length());
            }
        });
    }
    for &(impact, bounds) in group {
        reached(grid, &impact, bounds, &mut |coord, strength, offset| {
            let Some(sum) = sums
                .get_mut(place(coord))
                .filter(|sum| sum.bound * BOUND_SLACK >= strength)
            else {
                return;
            };
            let distance = ragged_distance(offset);
            if distance <= impact.radius {
                sum.stress += impact.stress_at(distance);
                sum.core += impact.stress_at(distance + RIM_METERS);
            }
        });
    }
    let mut sum = sums.iter();
    for z in low[2]..=high[2] {
        for y in low[1]..=high[1] {
            for x in low[0]..=high[0] {
                if let Some(sum) = sum.next()
                    && sum.stress > 0.0
                {
                    let coord = Coord {
                        x: x as u32,
                        y: y as u32,
                        z: z as u32,
                    };
                    found.push((key(coord), sum.stress, sum.core));
                }
            }
        }
    }
}

/// Narrows the boxes of the impacts of a group to the cells that can fail.
///
/// The impacts together leave at most `peak` in a cell, and less the
/// further the cell is from all of them: beyond a distance that follows
/// from `peak` and `weakest`, the strength of the weakest material, no cell
/// fails. Each box is cut down to the box around the cells within that
/// distance of some impact of the group, and an impact whose box holds none
/// of them is left out. A hit that barely breaks anything then costs the few
/// cells beside it, not every cell within its radius.
fn narrowed(
    grid: &Grid,
    group: &[(Impact, Bounds)],
    peak: f32,
    weakest: f32,
) -> Vec<(Impact, Bounds)> {
    let dims = grid.dims();
    let falloff = group
        .iter()
        .fold(0.0_f32, |most, (impact, _)| most.max(impact.falloff));
    let ratio = select_max(peak * BOUND_SLACK / weakest - 1.0, 0.0);
    let failing = falloff * ratio.sqrt();
    let near = group
        .iter()
        .filter_map(|(impact, _)| {
            let reach =
                select_min(failing, impact.radius) * (1.0 + WOBBLE) + 0.015 + VOXEL_SIZE_METERS;
            let (min_x, max_x) = span(impact.local.x, reach, dims.x);
            let (min_y, max_y) = span(impact.local.y, reach, dims.y);
            let (min_z, max_z) = span(impact.local.z, reach, dims.z);
            (min_x <= max_x && min_y <= max_y && min_z <= max_z)
                .then_some(([min_x, min_y, min_z], [max_x, max_y, max_z]))
        })
        .reduce(|(low, high): Bounds, (first, last)| {
            (
                [0, 1, 2].map(|axis| low[axis].min(first[axis])),
                [0, 1, 2].map(|axis| high[axis].max(last[axis])),
            )
        });
    let Some((low, high)) = near else {
        return Vec::new();
    };
    group
        .iter()
        .filter_map(|&(impact, (first, last))| {
            let cut: Bounds = (
                [0, 1, 2].map(|axis| low[axis].max(first[axis])),
                [0, 1, 2].map(|axis| high[axis].min(last[axis])),
            );
            (0..3)
                .all(|axis| cut.0[axis] <= cut.1[axis])
                .then_some((impact, cut))
        })
        .collect()
}

/// Whether two boxes of cells share a cell.
fn overlap((low, high): Bounds, (first, last): Bounds) -> bool {
    (0..3).all(|axis| low[axis] <= last[axis] && first[axis] <= high[axis])
}

impl Damage {
    /// Creates an empty field for a grid.
    pub fn new(grid: &Grid) -> Self {
        Self {
            carved: Vec::new(),
            holes: 0,
            impacts: Vec::new(),
            peak: 0.0,
            spare_energy: 0.0,
            crushed: Crushed::default(),
            taken: CellBits::new(grid.dims().volume()),
            severances: Vec::new(),
        }
    }

    /// The impacts that reach the grid, each with the box it reaches, in
    /// groups: two impacts whose boxes share a cell are in one group, so no
    /// cell takes stress from two groups. The groups are in the order of
    /// their first impacts and the impacts of a group in the order they were
    /// added. More than [`GROUPED_IMPACTS`] impacts are one group.
    fn groups(&self, grid: &Grid) -> Vec<Vec<(Impact, Bounds)>> {
        let reaching: Vec<(Impact, Bounds)> = self
            .impacts
            .iter()
            .filter_map(|impact| reach_of(grid, impact).map(|bounds| (*impact, bounds)))
            .collect();
        if reaching.len() > GROUPED_IMPACTS {
            return vec![reaching];
        }
        let mut first: Vec<usize> = (0..reaching.len()).collect();
        for later in 1..reaching.len() {
            for earlier in 0..later {
                if !overlap(reaching[earlier].1, reaching[later].1) {
                    continue;
                }
                let (from, to) = (first[later], first[earlier]);
                if from != to {
                    let (from, to) = (from.max(to), from.min(to));
                    for slot in &mut first {
                        if *slot == from {
                            *slot = to;
                        }
                    }
                }
            }
        }
        let mut groups: Vec<Vec<(Impact, Bounds)>> = Vec::new();
        let mut group_of = vec![usize::MAX; reaching.len()];
        for (index, &entry) in reaching.iter().enumerate() {
            let lead = first[index];
            if group_of[lead] == usize::MAX {
                group_of[lead] = groups.len();
                groups.push(Vec::new());
            }
            groups[group_of[lead]].push(entry);
        }
        groups
    }

    /// The cells that can fail under the impacts, by key in ascending order,
    /// each with its stress and its stress from [`RIM_METERS`] further away.
    ///
    /// A group of impacts whose peaks together stay below the strength of the
    /// weakest material the grid may hold is left out: no cell can fail
    /// under it.
    fn stressed(&self, grid: &Grid) -> Vec<(u32, f32, f32)> {
        let weakest = grid.weakest_strength();
        if self.impacts.is_empty() || self.peak < weakest {
            return Vec::new();
        }
        let mut found = Vec::new();
        let mut groups = 0;
        for group in self.groups(grid) {
            let peak: f32 = group
                .iter()
                .map(|(impact, _)| select_max(impact.peak, 0.0))
                .sum();
            if peak * BOUND_SLACK >= weakest {
                group_stress(grid, &narrowed(grid, &group, peak, weakest), &mut found);
                groups += 1;
            }
        }
        if groups > 1 {
            found.sort_unstable_by_key(|&(key, _, _)| key);
        }
        found
    }

    /// Every cell of `grid` a hole removed or an impact stressed, with its
    /// mark, in grid order: x fastest, then y, then z. `grid` is the grid
    /// the impacts and holes were added for.
    ///
    /// The stress of the impacts is left out, and no cell is marked for it,
    /// when the peaks of all the impacts together stay below the strength of
    /// the weakest material the grid may hold: no cell can then fail under
    /// it.
    pub(crate) fn marked(&self, grid: &Grid) -> Vec<(Coord, Mark)> {
        let stressed = self.stressed(grid);
        let mut ordered;
        let carved = if self.holes > 1 {
            ordered = self.carved.clone();
            ordered.sort_by_key(|&(key, _)| key);
            ordered.dedup_by_key(|entry| entry.0);
            ordered.as_slice()
        } else {
            self.carved.as_slice()
        };
        let mut marks = Vec::with_capacity(carved.len() + stressed.len());
        let (mut hole, mut hit) = (carved.iter().peekable(), stressed.iter().peekable());
        loop {
            let next = match (hole.peek(), hit.peek()) {
                (Some(&&(carved_key, _)), Some(&&(key, _, _))) => carved_key.min(key),
                (Some(&&(key, _)), None) | (None, Some(&&(key, _, _))) => key,
                (None, None) => break,
            };
            let mut mark = Mark {
                stress: 0.0,
                core: 0.0,
                carved: Carved::No,
            };
            if let Some(&(_, carved)) = hole.next_if(|entry| entry.0 == next) {
                mark.carved = carved;
            }
            if let Some(&(_, stress, core)) = hit.next_if(|entry| entry.0 == next) {
                mark.stress = stress;
                mark.core = core;
            }
            marks.push((cell(next), mark));
        }
        marks
    }

    /// Notes one impact on the grid.
    ///
    /// `body` is the pose of the body that owns the grid and `point` the impact
    /// in world space. The stress it leaves in a cell falls off with the
    /// ragged distance of the cell, so what fails is a rough ball.
    pub fn add_impact(
        &mut self,
        _grid: &Grid,
        body: &Transform,
        point: Vec3,
        impulse: f32,
        params: &ImpactParams,
    ) {
        let size = VOXEL_SIZE_METERS;
        let force = impulse / params.fixed_step_seconds;
        let peak = force / (size * size);
        self.impacts.push(Impact {
            local: body.basis.transposed().apply(point - body.origin),
            peak,
            radius: params.radius,
            falloff: select_max(params.falloff_radius, size * 0.5),
        });
        self.peak += select_max(peak, 0.0);
    }

    /// Carves one hole out of the solid cells it reaches, on the calling
    /// thread. See [`Damage::add_hole_on`].
    pub fn add_hole(&mut self, grid: &Grid, body: &Transform, hole: &Hole) {
        self.add_hole_on(grid, body, hole, &Alone);
    }

    /// Carves one hole out of the solid cells it reaches.
    ///
    /// `body` is the pose of the body that owns the grid. A cell is removed
    /// when its ragged distance from the middle of the hole is within the
    /// radius of its material's class and its material has a finite strength.
    /// A removed cell within [`RIM_METERS`] of the edge of any of the three
    /// radii is pulverised and the rest come away as debris. A cell an
    /// earlier hole of the step removed is left as that hole had it.
    ///
    /// A hole that reaches at least [`SPREAD_HOLE_CELLS`] cells has its
    /// layers looked through as jobs of `spread`; what is listed is the same
    /// either way.
    pub fn add_hole_on(&mut self, grid: &Grid, body: &Transform, hole: &Hole, spread: &dyn Spread) {
        let radii = hole.radii();
        if radii[0] <= 0.0 {
            return;
        }
        let local = body.basis.transposed().apply(hole.point - body.origin);
        let dims = grid.dims();
        let reach = radii[0] * (1.0 + WOBBLE) + VOXEL_SIZE_METERS;
        let (min_x, max_x) = span(local.x, reach, dims.x);
        let (min_y, max_y) = span(local.y, reach, dims.y);
        let (min_z, max_z) = span(local.z, reach, dims.z);
        if min_x > max_x || min_y > max_y || min_z > max_z {
            return;
        }
        let ball = Ball {
            grid,
            local,
            radii,
            rows: (min_y, max_y),
            along: (min_x, max_x),
        };
        let layers = (max_z - min_z + 1) as usize;
        let reached = layers * (max_y - min_y + 1) as usize * (max_x - min_x + 1) as usize;
        let before = self.carved.len();
        if reached < SPREAD_HOLE_CELLS {
            let mut found = Vec::new();
            for z in min_z..=max_z {
                ball.carve_layer(z, &mut found);
            }
            self.take(grid, &found);
        } else {
            let slabs = gather(spread, layers.div_ceil(SLAB_LAYERS), |slab| {
                let first = min_z + (slab * SLAB_LAYERS) as i32;
                let mut found = Vec::new();
                for z in first..=max_z.min(first + SLAB_LAYERS as i32 - 1) {
                    ball.carve_layer(z, &mut found);
                }
                found
            });
            for found in &slabs {
                self.take(grid, found);
            }
        }
        if self.carved.len() > before {
            self.holes += 1;
        }
    }

    /// Lists the cells of `found`, which a hole removes, except those an
    /// earlier hole has listed.
    fn take(&mut self, grid: &Grid, found: &[(u32, Carved)]) {
        for &(key, carved) in found {
            let index = grid.index_of(cell(key));
            if !self.taken.holds(index) {
                self.taken.set(index);
                self.carved.push((key, carved));
            }
        }
    }

    /// Keeps what a structure gave way at, to be severed in the grid by
    /// [`Damage::sever`] before the fracture of the field is found.
    pub fn add_severance(&mut self, severance: Severance) {
        self.severances.push(severance);
        self.holes += 2;
    }

    /// Severs what was kept with [`Damage::add_severance`]: the voxels of
    /// `grid` that [`Severance::cells`] names, and that no hole or crush
    /// took, are pulverised. Finding them takes going through the blocks
    /// the breaks run through, as jobs of `spread`, so this is called where
    /// the fracture is found and not where the structure gave way.
    pub fn sever(&mut self, grid: &Grid, spread: &dyn Spread) {
        let mut parted = Vec::new();
        for severance in std::mem::take(&mut self.severances) {
            severance.cells_on(grid, spread, &mut parted);
        }
        for coord in parted {
            if !grid.contains(coord) {
                continue;
            }
            let index = grid.index_of(coord);
            if grid.cells().get(index).is_some_and(|&id| id != 0) && !self.taken.holds(index) {
                self.taken.set(index);
                self.carved.push((key(coord), Carved::Dust));
            }
        }
    }

    /// What the crushes added so far came to.
    pub const fn crushed(&self) -> Crushed {
        self.crushed
    }

    /// Crushes the cells the energy of a collision pays for.
    ///
    /// `body` is the pose of the body that owns the grid. The crush starts
    /// at the cells within [`CRUSH_SEED_CELLS`] of where the bodies touched,
    /// and at those about as near that touch a cell a hole or a crush of the
    /// step took, and spreads from cell to touching cell, always to the cell
    /// of the least ragged distance from the point. Of that distance the
    /// part across the way the bodies closed counts by
    /// [`CRUSH_FLATTENING`], so what goes is a rough layer that is wider than
    /// deep, and a crush never leaps a gap. Only cells in the way of the box
    /// of the other body, and within [`CRUSH_PUNCH`] of the point along it,
    /// are taken, when the crush names it, the edge of the way moved by a
    /// grain of [`CRUSH_GRAIN`], and none whose ragged distance from the
    /// point is beyond [`MAXIMUM_CRUSH_REACH`].
    ///
    /// A cell costs [`CRUSH_COST`] of the strength of its material times its volume and comes
    /// away as debris, or as dust within [`CRUSH_RIM`] of the edge of the way
    /// of the other body. A cell of infinite strength is never taken, and neither
    /// is one that costs more than is left, nor does the crush spread
    /// through either. Of what a crush cannot spend the next crush of the
    /// grid spends up to [`CRUSH_SPARE_JOULES`]; a crush that took cells, or
    /// started where an earlier one of the step had, and ran out of cells it
    /// could reach, none of them too dear, has what is left counted as
    /// passed in [`Damage::crushed`] instead.
    pub fn add_crush(&mut self, grid: &Grid, body: &Transform, crush: &Crush) {
        let size = VOXEL_SIZE_METERS;
        let cheapest = grid.weakest_strength() * (size * size * size) * CRUSH_COST;
        let offered = select_max(crush.energy, 0.0);
        let budget = self.spare_energy + offered;
        if !cheapest.is_finite() || !budget.is_finite() {
            return;
        }
        self.crushed.offered += offered;
        self.spare_energy = select_min(budget, CRUSH_SPARE_JOULES);
        if cheapest <= 0.0 || budget < cheapest {
            return;
        }
        let inverse = body.inverse_orthonormal();
        let along = inverse.basis.apply(crush.direction);
        let press = Press {
            local: inverse.transform_point(crush.point),
            along,
            way: crush.against.map(|(pose, size)| {
                let into = pose.inverse_orthonormal().compose(body);
                Way {
                    into,
                    along: into.basis.apply(along),
                    size,
                }
            }),
        };
        let dims = grid.dims();
        let mut queued = CellBits::new(dims.volume());
        let mut front: BinaryHeap<Reverse<(u32, u32)>> = BinaryHeap::new();
        let seed = CRUSH_SEED_CELLS * size;
        let around = seed / CRUSH_FLATTENING + size;
        let (min_x, max_x) = span(press.local.x, around, dims.x);
        let (min_y, max_y) = span(press.local.y, around, dims.y);
        let (min_z, max_z) = span(press.local.z, around, dims.z);
        let mut cleared = false;
        for z in min_z..=max_z {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let coord = Coord {
                        x: x as u32,
                        y: y as u32,
                        z: z as u32,
                    };
                    let empty = grid
                        .cells()
                        .get(grid.index_of(coord))
                        .is_none_or(|id| *id == 0);
                    if empty {
                        continue;
                    }
                    cleared |= self.taken.holds(grid.index_of(coord));
                    let within = if self.beside_taken(grid, coord) {
                        f32::INFINITY
                    } else {
                        seed
                    };
                    if let Some((distance, _)) = self.pressed(grid, &press, coord, within) {
                        queued.set(grid.index_of(coord));
                        front.push(Reverse((distance.to_bits(), key(coord))));
                    }
                }
            }
        }
        let mut left = budget;
        let mut blocked = false;
        let mut found: Vec<(u32, Carved)> = Vec::new();
        while let Some(Reverse((_, next))) = front.pop() {
            if left < cheapest {
                blocked = true;
                break;
            }
            let coord = cell(next);
            let Some((_, cost)) = self.pressed(grid, &press, coord, f32::INFINITY) else {
                continue;
            };
            if cost > left {
                blocked = true;
                continue;
            }
            left -= cost;
            self.taken.set(grid.index_of(coord));
            found.push((next, press.leaves(coord)));
            for beside in beside(dims, coord) {
                let index = grid.index_of(beside);
                if queued.holds(index) {
                    continue;
                }
                if let Some((distance, _)) = self.pressed(grid, &press, beside, f32::INFINITY) {
                    queued.set(index);
                    front.push(Reverse((distance.to_bits(), key(beside))));
                }
            }
        }
        if blocked || (found.is_empty() && !cleared) {
            self.spare_energy = select_min(left, CRUSH_SPARE_JOULES);
        } else {
            self.spare_energy = 0.0;
            self.crushed.passed += select_min(left, offered);
        }
        if found.is_empty() {
            return;
        }
        found.sort_unstable_by_key(|&(key, _)| key);
        self.carved.extend(found);
        self.holes += 1;
    }

    /// The ragged distance of a cell from where the bodies of a crush
    /// touched, in metres, the part across the way they closed counted by
    /// [`CRUSH_FLATTENING`], and what the cell costs in joules; none for a
    /// cell the crush cannot take: an empty one, one a hole or a crush took,
    /// one of infinite strength, one out of the way of the other body, one
    /// whose ragged distance from the point, uncounted, is beyond
    /// [`MAXIMUM_CRUSH_REACH`] and one whose counted one is beyond `within`.
    fn pressed(&self, grid: &Grid, press: &Press, coord: Coord, within: f32) -> Option<(f32, f32)> {
        let size = VOXEL_SIZE_METERS;
        let index = grid.index_of(coord);
        let material = grid.cells().get(index).copied().filter(|&id| id != 0)?;
        if self.taken.holds(index) {
            return None;
        }
        let cost =
            grid.palette().get(usize::from(material))?.strength * (size * size * size) * CRUSH_COST;
        if !cost.is_finite() {
            return None;
        }
        let center = center_of(coord);
        let offset = (center - press.local) / size;
        let far = offset.length() * size;
        if far > MAXIMUM_CRUSH_REACH * (1.0 + WOBBLE) + 0.05
            || (far > MAXIMUM_CRUSH_REACH / (1.0 + WOBBLE) - 0.05
                && ragged_distance(offset) > MAXIMUM_CRUSH_REACH)
        {
            return None;
        }
        let depth = offset.dot(press.along);
        if let Some(way) = &press.way {
            let grain = wave(
                (center.x * 6.5 + center.y * 8.1 + center.z * 14.9) * PER_TURN
                    + wave((center.x + center.z) * 0.35) * 0.5,
            );
            if (depth * size).abs() > CRUSH_PUNCH + CRUSH_GRAIN * grain
                || !way.holds(center, CRUSH_MARGIN + CRUSH_GRAIN * grain)
            {
                return None;
            }
        }
        let across = offset - press.along * depth;
        let flat = press.along * depth + across * CRUSH_FLATTENING;
        let nearest = (flat.length() * size - 0.015) / (1.0 + WOBBLE);
        if nearest > within {
            return None;
        }
        let distance = ragged_distance(flat);
        (distance <= within).then_some((distance, cost))
    }

    /// Whether a cell shares a face with a cell a hole or a crush took.
    fn beside_taken(&self, grid: &Grid, coord: Coord) -> bool {
        beside(grid.dims(), coord).any(|beside| self.taken.holds(grid.index_of(beside)))
    }
}

/// The cells of a grid of `dims` that share a face with a cell.
fn beside(dims: crate::grid::Dims, coord: Coord) -> impl Iterator<Item = Coord> {
    let at = [coord.x, coord.y, coord.z];
    let ends = [dims.x, dims.y, dims.z];
    (0..3).flat_map(move |axis| {
        [-1_i64, 1].into_iter().filter_map(move |step| {
            let moved = u32::try_from(i64::from(at[axis]) + step).ok()?;
            if moved >= ends[axis] {
                return None;
            }
            let mut beside = at;
            beside[axis] = moved;
            Some(Coord {
                x: beside[0],
                y: beside[1],
                z: beside[2],
            })
        })
    })
}

/// Cells a hole reaches from which its layers are looked through as
/// separate jobs: a smaller hole is carved before the jobs have started.
const SPREAD_HOLE_CELLS: usize = 1 << 15;

/// Layers of a hole one job looks through.
const SLAB_LAYERS: usize = 4;

/// A hole in the frame of the grid it is carved out of.
struct Ball<'a> {
    /// The grid.
    grid: &'a Grid,
    /// The middle of the hole in the frame of the grid, in metres.
    local: Vec3,
    /// The radii of the three classes of materials, softest first.
    radii: [f32; 3],
    /// The first and last row the hole reaches.
    rows: (i32, i32),
    /// The first and last cell along x the hole reaches.
    along: (i32, i32),
}

impl Ball<'_> {
    /// Appends to `found` the cells of the layer `z` the hole removes, by
    /// key in grid order, with what becomes of each.
    fn carve_layer(&self, z: i32, found: &mut Vec<(u32, Carved)>) {
        let [soft, medium, hard] = self.radii;
        let radii = self.radii;
        let (grid, local) = (self.grid, self.local);
        let size = VOXEL_SIZE_METERS;
        let (min_x, max_x) = self.along;
        let in_rim =
            |distance: f32, radius: f32| distance < radius && distance > radius - RIM_METERS;
        let palette = grid.palette();
        let limit_of = |id: u8| {
            let breakable = palette
                .get(usize::from(id))
                .is_some_and(|entry| entry.strength.is_finite());
            match material_hardness(material_type(id)) {
                class @ 0..=2 if breakable => radii[usize::from(class)],
                _ => 0.0,
            }
        };
        let mut cached: (u8, f32) = (0, 0.0);
        let furthest = (soft * (1.0 + WOBBLE) + 0.015) / size;
        let cells = grid.cells();
        let across = (z as f32 + 0.5) - local.z / size;
        for y in self.rows.0..=self.rows.1 {
            let up = (y as f32 + 0.5) - local.y / size;
            let left = furthest * furthest - (across * across + up * up);
            if left < 0.0 {
                continue;
            }
            let half = left.sqrt() + 1.0;
            let middle = local.x / size;
            let first = min_x.max((middle - half) as i32);
            let last = max_x.min((middle + half) as i32);
            if first > last {
                continue;
            }
            let start = grid.index_of(Coord {
                x: first as u32,
                y: y as u32,
                z: z as u32,
            });
            let Some(row) = cells.get(start..=start + (last - first) as usize) else {
                continue;
            };
            for (x, &material) in (first..).zip(row) {
                if material == 0 {
                    continue;
                }
                let limit = if cached.0 == material {
                    cached.1
                } else {
                    cached = (material, limit_of(material));
                    cached.1
                };
                if limit <= 0.0 {
                    continue;
                }
                let center = Vec3::new(
                    (x as f32 + 0.5) * size,
                    (y as f32 + 0.5) * size,
                    (z as f32 + 0.5) * size,
                );
                let distance = ragged_distance((center - local) / size);
                if distance >= limit {
                    continue;
                }
                let dust =
                    in_rim(distance, soft) || in_rim(distance, medium) || in_rim(distance, hard);
                let coord = Coord {
                    x: x as u32,
                    y: y as u32,
                    z: z as u32,
                };
                found.push((key(coord), if dust { Carved::Dust } else { Carved::Debris }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::{MaterialType, default_material, material_band_first};
    use crate::grid::{CellBox, Dims};

    /// A block of 40 cells a side whose lower half along x is plaster, then a
    /// quarter of brick and a quarter of rock.
    fn layered() -> Grid {
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let side = 40;
        let Ok(mut grid) = Grid::new(
            Dims {
                x: side,
                y: side,
                z: side,
            },
            Vec3::ZERO,
            &palette,
        ) else {
            panic!("the grid should be valid");
        };
        let slab = |first: u32, last: u32| CellBox {
            min: Coord {
                x: first,
                y: 0,
                z: 0,
            },
            max: Coord {
                x: last,
                y: side - 1,
                z: side - 1,
            },
        };
        let plaster = material_band_first(MaterialType::Plaster);
        let brick = material_band_first(MaterialType::Brick);
        let rock = material_band_first(MaterialType::Rock);
        assert!(grid.fill(slab(0, 19), plaster).is_ok());
        assert!(grid.fill(slab(20, 29), brick).is_ok());
        assert!(grid.fill(slab(30, 39), rock).is_ok());
        grid
    }

    /// The ragged distance stays within the wobble of the true one.
    #[test]
    fn the_ragged_distance_follows_the_true_one() {
        for index in 0..500_u32 {
            let turn = index as f32 * 2.399_963;
            let height = 1.0 - 2.0 * (index as f32 + 0.5) / 500.0;
            let ring = (1.0 - height * height).sqrt();
            let offset = Vec3::new(ring * turn.cos(), height, ring * turn.sin()) * 20.0;
            let ragged = ragged_distance(offset);
            assert!(ragged > 2.0 / (1.0 + WOBBLE) - 0.06, "{ragged}");
            assert!(ragged < 2.0 / (1.0 - WOBBLE) + 0.06, "{ragged}");
        }
        assert!(ragged_distance(Vec3::ZERO).abs() < 1e-6);
    }

    /// A hole takes soft material further out than hard material and never
    /// rock, and pulverises the cells at its edge.
    #[test]
    fn a_hole_removes_by_hardness() {
        let grid = layered();
        let mut damage = Damage::new(&grid);
        damage.add_hole(
            &grid,
            &Transform::IDENTITY,
            &Hole {
                point: Vec3::new(2.0, 2.0, 2.0),
                soft_radius: 1.5,
                medium_radius: 0.6,
                hard_radius: 0.0,
            },
        );
        let marked = damage.marked(&grid);
        assert!(!marked.is_empty());
        let (mut plaster, mut brick, mut dust, mut debris) = (0, 0, 0, 0);
        for (coord, mark) in &marked {
            assert_ne!(mark.carved, Carved::No);
            assert!(coord.x < 30, "rock never goes");
            if coord.x < 20 {
                plaster += 1;
            } else {
                brick += 1;
                assert!(coord.x < 28, "brick goes only near the middle");
            }
            if mark.carved == Carved::Dust {
                dust += 1;
            } else {
                debris += 1;
            }
        }
        assert!(plaster > 4 * brick);
        assert!(brick > 0);
        assert!(dust > 0);
        assert!(debris > dust);
    }

    /// A hole narrower than the rim leaves nothing but dust.
    #[test]
    fn a_small_hole_is_all_dust() {
        let grid = layered();
        let mut damage = Damage::new(&grid);
        damage.add_hole(
            &grid,
            &Transform::IDENTITY,
            &Hole {
                point: Vec3::new(1.0, 2.0, 2.0),
                soft_radius: 0.18,
                medium_radius: 0.0,
                hard_radius: 0.0,
            },
        );
        let marked = damage.marked(&grid);
        assert!(!marked.is_empty());
        assert!(marked.iter().all(|(_, mark)| mark.carved == Carved::Dust));
    }

    /// A crush breaks off the cells its energy pays for and no more, nearest
    /// where the bodies touched and wider than deep.
    #[test]
    fn a_crush_spends_its_energy_from_the_contact_inwards() {
        let grid = layered();
        let mut damage = Damage::new(&grid);
        damage.add_crush(
            &grid,
            &Transform::IDENTITY,
            &Crush {
                point: Vec3::new(0.0, 2.0, 2.0),
                direction: Vec3::new(1.0, 0.0, 0.0),
                energy: (200.0 * 400.0 + 20.0) * CRUSH_COST,
                against: None,
            },
        );
        let marked = damage.marked(&grid);
        assert_eq!(marked.len(), 400);
        assert!(marked.iter().all(|(_, mark)| mark.carved == Carved::Debris));
        assert!(
            marked
                .windows(2)
                .all(|pair| key(pair[0].0) < key(pair[1].0))
        );
        let deepest = marked.iter().map(|(coord, _)| coord.x).max().unwrap_or(0);
        let widest = marked
            .iter()
            .map(|(coord, _)| coord.y.abs_diff(20))
            .max()
            .unwrap_or(0);
        assert!(deepest >= 2, "{deepest}");
        assert!(widest > deepest + 1, "{deepest} deep, {widest} wide");
    }

    /// A crush spreads from cell to touching cell and never leaps a gap,
    /// however much energy is left over.
    #[test]
    fn a_crush_never_leaps_a_gap() {
        let mut grid = layered();
        let gap = CellBox {
            min: Coord { x: 5, y: 0, z: 0 },
            max: Coord { x: 6, y: 39, z: 39 },
        };
        assert!(grid.fill(gap, 0).is_ok());
        let mut damage = Damage::new(&grid);
        damage.add_crush(
            &grid,
            &Transform::IDENTITY,
            &Crush {
                point: Vec3::new(0.0, 2.0, 2.0),
                direction: Vec3::new(1.0, 0.0, 0.0),
                energy: 1.0e6 * CRUSH_COST,
                against: None,
            },
        );
        let marked = damage.marked(&grid);
        assert!(marked.len() > 4000, "{}", marked.len());
        assert!(marked.iter().all(|(coord, _)| coord.x < 5));
        assert!(damage.crushed().passed <= 0.0, "the energy ran out");
    }

    /// A crush against a body takes only the cells in the way of its box,
    /// with a ragged edge, and what it cannot spend there has passed.
    #[test]
    fn a_crush_stays_in_the_way_of_the_other_body() {
        let grid = layered();
        let mut damage = Damage::new(&grid);
        let other = Transform::new(voxel_math::Basis::IDENTITY, Vec3::new(-1.0, 1.5, 1.5));
        damage.add_crush(
            &grid,
            &Transform::IDENTITY,
            &Crush {
                point: Vec3::new(0.0, 2.0, 2.0),
                direction: Vec3::new(1.0, 0.0, 0.0),
                energy: 6.0e6,
                against: Some((other, Vec3::new(1.0, 1.0, 1.0))),
            },
        );
        let marked = damage.marked(&grid);
        assert!(marked.len() >= 64 * 5, "{}", marked.len());
        let mut widths = std::collections::HashSet::new();
        for (coord, _) in &marked {
            assert!((7..=32).contains(&coord.y), "{coord:?}");
            assert!((7..=32).contains(&coord.z), "{coord:?}");
            if coord.z == 20 {
                widths.insert((coord.x, coord.y.max(20)));
            }
        }
        let reach = |x: u32| widths.iter().filter(|at| at.0 == x).map(|at| at.1).max();
        assert!((0..5).any(|x| reach(x) != reach(0)), "the edge is ragged");
        assert!(marked.iter().all(|(coord, _)| coord.x < 8), "it punches");
        let crushed = damage.crushed();
        assert!(crushed.passed > 1.0e6, "{crushed:?}");
        assert!(crushed.passed < crushed.offered);
    }

    /// A fracture that spares rubble leaves debris that would come away as
    /// a piece below the least size where it is: nothing of it fails, where
    /// the plain fracture breaks it off.
    #[test]
    fn a_sparing_fracture_leaves_small_debris_in_place() {
        let grid = layered();
        let mut damage = Damage::new(&grid);
        damage.add_crush(
            &grid,
            &Transform::IDENTITY,
            &Crush {
                point: Vec3::new(0.0, 2.0, 2.0),
                direction: Vec3::new(1.0, 0.0, 0.0),
                energy: (200.0 * 400.0 + 20.0) * CRUSH_COST,
                against: None,
            },
        );
        let Some(plain) = crate::fracture::Fracture::analyze(&grid, &damage, -1, false, true)
        else {
            panic!("the crush breaks cells off");
        };
        assert_eq!(plain.failed_cells().len(), 400);
        let spared = crate::fracture::Fracture::analyze_sparing(
            &grid,
            &damage,
            (-1, false),
            (true, 4000),
            &Alone,
        );
        assert!(spared.is_none(), "a piece of 400 cells is spared");
        let kept = crate::fracture::Fracture::analyze_sparing(
            &grid,
            &damage,
            (-1, false),
            (true, 100),
            &Alone,
        );
        assert!(kept.is_some_and(|found| found.failed_cells().len() == 400));
    }

    /// A crush takes rock for ten times and brick for three times what
    /// plaster costs, and what it cannot spend the next crush spends.
    #[test]
    fn a_crush_pays_for_each_material() {
        let grid = layered();
        let mut damage = Damage::new(&grid);
        let at = |x: f32, energy: f32| Crush {
            point: Vec3::new(x, 2.0, 2.0),
            direction: Vec3::new(1.0, 0.0, 0.0),
            energy: energy * CRUSH_COST,
            against: None,
        };
        damage.add_crush(&grid, &Transform::IDENTITY, &at(3.5, 1900.0));
        assert!(damage.marked(&grid).is_empty(), "rock costs 2000 a cell");
        damage.add_crush(&grid, &Transform::IDENTITY, &at(3.5, 2200.0));
        assert_eq!(damage.marked(&grid).len(), 2);
        let mut damage = Damage::new(&grid);
        damage.add_crush(&grid, &Transform::IDENTITY, &at(2.5, 1900.0));
        assert_eq!(damage.marked(&grid).len(), 3, "brick costs 600 a cell");
        let mut damage = Damage::new(&grid);
        damage.add_crush(&grid, &Transform::IDENTITY, &at(0.0, 150.0));
        assert!(damage.marked(&grid).is_empty());
        damage.add_crush(&grid, &Transform::IDENTITY, &at(0.0, 150.0));
        assert_eq!(damage.marked(&grid).len(), 1);
    }

    /// The radii of a hole are brought into order.
    #[test]
    fn radii_are_ordered() {
        let hole = Hole {
            point: Vec3::ZERO,
            soft_radius: 9.0,
            medium_radius: 7.0,
            hard_radius: -1.0,
        };
        assert_eq!(
            hole.radii(),
            [MAXIMUM_HOLE_RADIUS, MAXIMUM_HOLE_RADIUS, 0.0]
        );
    }

    /// The wave stays within a thousandth of a sine and never leaves the
    /// range of one, on both sides of zero and far from it.
    #[test]
    fn the_wave_follows_a_sine() {
        for step in -40_000..40_000_i32 {
            let turns = step as f32 * 0.001;
            let found = wave(turns);
            let expected = (f64::from(turns) * std::f64::consts::TAU).sin() as f32;
            assert!(
                (found - expected).abs() < 2.0e-3,
                "{turns}: {found} {expected}"
            );
            assert!(found.abs() <= 1.0);
        }
    }
}
