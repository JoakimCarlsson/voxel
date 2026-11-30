//! Which cells of a grid fail under stress or are carved by holes, and which
//! groups of cells stay connected afterwards.
//!
//! Connectivity is found over runs, not cells: every row of the grid is cut
//! into runs of consecutive cells along x, and runs that share an x in
//! neighbouring rows are joined. A solid grid has a run or two a row, so
//! grouping a grid of a million cells joins a few thousand runs instead of
//! flooding a million cells, and only the stressed box is searched for
//! failures.
//!
//! Not every failed cell comes away as debris. The cells at the rim of what
//! breaks are pulverised, and the debris is cut by a few random planes whose
//! cells are pulverised as well, so a hit leaves a ragged hole and chunks
//! that fall apart instead of one lump the shape of the hole.

use voxel_math::{Vec3, select_max};

use crate::damage::{Carved, Damage};
use crate::grid::{Coord, Dims, Grid, VOXEL_SIZE_METERS, first_empty, first_solid};

/// Which kind of group of a [`Fracture`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Face-connected groups of cells that held.
    Solid,
    /// Face-connected groups of cells that failed.
    Failed,
}

/// Consecutive cells along x within one row of a grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    /// The linear index of the first cell.
    pub(crate) start: usize,
    /// How many cells follow each other.
    pub(crate) len: usize,
}

/// A face-connected group of cells, cut out of the source grid as its own
/// grid.
#[derive(Debug)]
pub struct Component {
    /// The runs of the group in the source grid, in grid order.
    runs: Vec<Run>,
    /// The number of cells in the runs.
    count: usize,
    /// The smallest coordinates of the group.
    min: Coord,
    /// The largest coordinates of the group.
    max: Coord,
    /// Whether a cell of the group is at or below the anchor layer, or on a
    /// side face of a grid that is held at its sides.
    anchored: bool,
    /// The mass of the cells in kilograms; zero for the group that stays in
    /// the source, which is not weighed.
    mass: f32,
    /// The group as a grid, until the caller takes it.
    piece: Option<Grid>,
}

impl Component {
    /// The number of cells.
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Whether the group has no cells.
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The smallest coordinates.
    pub const fn min(&self) -> Coord {
        self.min
    }

    /// The largest coordinates.
    pub const fn max(&self) -> Coord {
        self.max
    }

    /// Whether the group is anchored.
    pub const fn anchored(&self) -> bool {
        self.anchored
    }

    /// The mass of the group in kilograms, from the densities of the source
    /// palette; zero for the group that stays in the source body.
    pub const fn mass(&self) -> f32 {
        self.mass
    }

    /// Hands out the group as a grid with an identity pose; `None` once taken.
    pub const fn take_piece(&mut self) -> Option<Grid> {
        self.piece.take()
    }
}

/// A cell that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailedCell {
    /// Where the cell was.
    pub coord: Coord,
    /// The material the cell held.
    pub material: u8,
}

/// What a step's stress did to one grid.
#[derive(Debug)]
pub struct Fracture {
    /// Every failed cell, in grid order: the pulverised ones and the debris.
    failed_cells: Vec<FailedCell>,
    /// The groups of cells that held.
    solid: Vec<Component>,
    /// The groups of failed cells that come away as debris.
    failed: Vec<Component>,
    /// The solid group that stays in the source body.
    retained: Option<usize>,
    /// The mass of the debris in kilograms.
    failed_mass: f32,
    /// The runs to clear from the source, when the groups were looked for
    /// around the failed cells alone and the runs of the retained group are
    /// therefore not known: the failed cells and the pieces that came loose.
    cleared: Option<Vec<Run>>,
}

impl Fracture {
    /// Finds the cells that fail under the stress or were carved by a hole,
    /// and groups the rest.
    ///
    /// A cell fails when a hole carved it or its stress reaches the strength
    /// of its material; a material of infinite strength never fails. The
    /// failed cells at the rim of what broke, and those on the planes that
    /// crack the debris, are pulverised: they are among
    /// [`Fracture::failed_cells`] and in no group. The rest are the
    /// [`Group::Failed`] groups.
    ///
    /// `anchor_below` is the layer at or below which a group is anchored;
    /// negative anchors none. `anchor_sides` also anchors every group with a
    /// cell on one of the four vertical faces of the grid: the first or last
    /// x, or the first or last z. A dynamic source keeps its largest group;
    /// any other keeps its largest anchored one. `None` when nothing fails.
    pub fn analyze(
        grid: &Grid,
        damage: &Damage,
        anchor_below: i32,
        anchor_sides: bool,
        dynamic_source: bool,
    ) -> Option<Self> {
        let (low, high) = damage.touched()?;
        let cells = grid.cells();
        let dims = grid.dims();
        let mut failed_cells = Vec::new();
        let mut debris = Vec::new();
        let mut failed_low = high;
        let mut failed_high = low;
        for (coord, mark) in damage.marked() {
            let material = cells.get(grid.index_of(coord)).copied().unwrap_or(0);
            if material == 0 {
                continue;
            }
            let strength = grid
                .palette()
                .get(usize::from(material))
                .map_or(f32::INFINITY, |entry| entry.strength);
            if !strength.is_finite() {
                continue;
            }
            let dust = match mark.carved {
                Carved::Dust => true,
                Carved::Debris => false,
                Carved::No if mark.stress >= strength => mark.core < strength,
                Carved::No => continue,
            };
            failed_low = lowest(failed_low, coord);
            failed_high = highest(failed_high, coord);
            failed_cells.push(FailedCell { coord, material });
            if !dust {
                debris.push(FailedCell { coord, material });
            }
        }
        if failed_cells.is_empty() {
            return None;
        }
        crack(&mut debris, failed_cells.len());
        let held = RowsWithout::new(grid, &failed_cells, (failed_low, failed_high));
        let broken = BoxOf::new(&debris, (failed_low, failed_high));
        let anchors = Anchors {
            below: anchor_below,
            sides: anchor_sides,
        };
        let failed = components(dims, &broken, (failed_low, failed_high), Anchors::NONE);

        let around = if grid.is_connected() {
            solid_around(
                grid,
                &held,
                (failed_low, failed_high),
                anchors,
                dynamic_source,
            )
        } else {
            None
        };
        let (solid, retained, cleared) = match around {
            Some(found) => {
                let mut cleared = found.loose;
                cleared.extend(runs_of(grid, &failed_cells));
                (found.solid, Some(found.retained), Some(cleared))
            }
            None => {
                let whole = Coord {
                    x: dims.x.saturating_sub(1),
                    y: dims.y.saturating_sub(1),
                    z: dims.z.saturating_sub(1),
                };
                let solid = components(dims, &held, (Coord { x: 0, y: 0, z: 0 }, whole), anchors);
                let retained = retained_group(&solid, dynamic_source);
                (solid, retained, None)
            }
        };
        let mut fracture = Self {
            failed_cells,
            solid,
            failed,
            retained,
            failed_mass: 0.0,
            cleared,
        };
        fracture.cut_pieces(grid);
        fracture.failed_mass = fracture.failed.iter().map(Component::mass).sum();
        Some(fracture)
    }

    /// Every failed cell, in grid order, whether it was pulverised or came
    /// away as debris.
    pub fn failed_cells(&self) -> &[FailedCell] {
        &self.failed_cells
    }

    /// The groups of one kind.
    pub fn groups(&self, group: Group) -> &[Component] {
        match group {
            Group::Solid => &self.solid,
            Group::Failed => &self.failed,
        }
    }

    /// The groups of one kind, to take their pieces.
    pub fn groups_mut(&mut self, group: Group) -> &mut [Component] {
        match group {
            Group::Solid => &mut self.solid,
            Group::Failed => &mut self.failed,
        }
    }

    /// The index of the solid group that stays in the source body.
    pub const fn retained(&self) -> Option<usize> {
        self.retained
    }

    /// The mass of the debris in kilograms: the failed cells that were not
    /// pulverised.
    pub const fn failed_mass(&self) -> f32 {
        self.failed_mass
    }

    /// Clears every cell of the source that is not in the retained group.
    /// What is left is one group, which the source remembers.
    pub fn retain_in(&self, source: &mut Grid) {
        let Some(group) = self.retained.and_then(|index| self.solid.get(index)) else {
            return;
        };
        match &self.cleared {
            Some(runs) => source.clear_runs(runs),
            None => source.retain_runs(&group.runs),
        }
        source.mark_connected();
    }

    /// Cuts every group except the retained one out of the source as a grid,
    /// and weighs it.
    fn cut_pieces(&mut self, source: &Grid) {
        let retained = self.retained;
        for (index, component) in self.solid.iter_mut().enumerate() {
            if retained != Some(index) {
                component.mass = mass_of(source, &component.runs);
                component.piece =
                    Some(source.extract(&component.runs, component.min, component.max));
            }
        }
        for component in &mut self.failed {
            component.mass = mass_of(source, &component.runs);
            component.piece = Some(source.extract(&component.runs, component.min, component.max));
        }
    }
}

/// Metres from a crack within which a cell of the debris is pulverised.
const CRACK_HALF_WIDTH: f32 = 0.05;

/// The most planes the debris of one fracture is cracked by.
const MAXIMUM_CRACKS: usize = 8;

/// Bits that look random, from a counter.
const fn scrambled(value: u32) -> u32 {
    let mut state = (value ^ 0x003D_0000 ^ (value >> 16)).wrapping_mul(9);
    state = (state ^ (state >> 4)).wrapping_mul(0x27D4_EB2D);
    state ^ (state >> 15)
}

/// A source of numbers that look random and follow from its seed alone.
struct Scatter(u32);

impl Scatter {
    /// The next number, from zero up to one.
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x000D_C769);
        (scrambled(self.0) >> 8) as f32 / 16_777_216.0
    }

    /// The next direction, of length one.
    fn direction(&mut self) -> Vec3 {
        let found = Vec3::new(
            self.unit() * 2.0 - 1.0,
            self.unit() * 2.0 - 1.0,
            self.unit() * 2.0 - 1.0,
        );
        let length = found.length();
        if length > 1.0e-4 {
            found / length
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        }
    }
}

/// Cracks the debris of a fracture: pulverises the cells that lie on a few
/// planes through it, so that it comes away as chunks.
///
/// The planes number two for each metre from the middle of the box of the
/// debris to its furthest face, at most [`MAXIMUM_CRACKS`]; each has a random
/// direction and passes within a quarter of that reach of the middle. A cell
/// whose centre is within [`CRACK_HALF_WIDTH`] of a plane is taken out of
/// `debris`, which is wide enough that no two cells on either side of a
/// plane share a face. The planes follow from the box of the debris, the
/// number of its cells and `failed`, the number of cells that failed, so the
/// same fracture cracks the same way.
fn crack(debris: &mut Vec<FailedCell>, failed: usize) {
    let Some(first) = debris.first() else {
        return;
    };
    let (low, high) = debris
        .iter()
        .fold((first.coord, first.coord), |(low, high), cell| {
            (lowest(low, cell.coord), highest(high, cell.coord))
        });
    let size = VOXEL_SIZE_METERS;
    let middle = Vec3::new(
        (low.x + high.x + 1) as f32,
        (low.y + high.y + 1) as f32,
        (low.z + high.z + 1) as f32,
    ) * (0.5 * size);
    let widest = (high.x - low.x).max(high.y - low.y).max(high.z - low.z) + 1;
    let reach = widest as f32 * (0.5 * size);
    let count = ((2.0 * reach) as usize).min(MAXIMUM_CRACKS);
    if count == 0 {
        return;
    }
    let seed = [low.x, low.y, low.z, high.x, high.y, high.z]
        .into_iter()
        .fold(
            debris.len() as u32 ^ (failed as u32).rotate_left(16),
            |seed, value| scrambled(seed ^ value),
        );
    let mut scatter = Scatter(seed);
    let planes: Vec<(Vec3, f32)> = (0..count)
        .map(|_| {
            let normal = scatter.direction();
            let through = middle + scatter.direction() * (scatter.unit() * reach * 0.5);
            (normal, normal.dot(through))
        })
        .collect();
    debris.retain(|cell| {
        let center = Vec3::new(
            cell.coord.x as f32 + 0.5,
            cell.coord.y as f32 + 0.5,
            cell.coord.z as f32 + 0.5,
        ) * size;
        planes
            .iter()
            .all(|&(normal, offset)| (normal.dot(center) - offset).abs() >= CRACK_HALF_WIDTH)
    });
}

/// The cells of `failed`, which are in grid order, as runs of the grid.
fn runs_of(grid: &Grid, failed: &[FailedCell]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for cell in failed {
        let index = grid.index_of(cell.coord);
        match runs.last_mut() {
            Some(run) if run.start + run.len == index && cell.coord.x != 0 => run.len += 1,
            _ => runs.push(Run {
                start: index,
                len: 1,
            }),
        }
    }
    runs
}

/// The smaller of two coordinates on every axis.
fn lowest(a: Coord, b: Coord) -> Coord {
    Coord {
        x: a.x.min(b.x),
        y: a.y.min(b.y),
        z: a.z.min(b.z),
    }
}

/// The larger of two coordinates on every axis.
fn highest(a: Coord, b: Coord) -> Coord {
    Coord {
        x: a.x.max(b.x),
        y: a.y.max(b.y),
        z: a.z.max(b.z),
    }
}

/// Cells the box of the failed cells is grown by on every side to look for
/// the pieces that came loose, from the first try to the last.
const AROUND_MARGINS: [u32; 3] = [6, 16, 40];

/// The groups a fracture leaves, found around the failed cells alone.
struct Around {
    /// The groups, in the order of their first cells. The retained group
    /// stands for everything that did not come loose and has no runs.
    solid: Vec<Component>,
    /// The index of the retained group.
    retained: usize,
    /// The runs of the groups that came loose.
    loose: Vec<Run>,
}

/// Whether a solid cell outside the box from `low` through `high` anchors
/// what it belongs to.
fn anchored_outside(grid: &Grid, (low, high): (Coord, Coord), anchors: Anchors) -> bool {
    let dims = grid.dims();
    let cells = grid.cells();
    let solid_outside = |y: u32, z: u32, first: u32, last: u32| {
        let row = grid.index_of(Coord { x: 0, y, z });
        let inside = (low.y..=high.y).contains(&y) && (low.z..=high.z).contains(&z);
        let any = |from: u32, to: u32| {
            from <= to
                && cells
                    .get(row + from as usize..=row + to as usize)
                    .is_some_and(|part| first_solid(part).is_some())
        };
        if !inside {
            return any(first, last);
        }
        (first < low.x && any(first, last.min(low.x - 1)))
            || (last > high.x && any(first.max(high.x + 1), last))
    };
    let end = Coord {
        x: dims.x - 1,
        y: dims.y - 1,
        z: dims.z - 1,
    };
    if anchors.below >= 0 {
        let top = u32::try_from(anchors.below).unwrap_or(0).min(end.y);
        for z in 0..=end.z {
            for y in 0..=top {
                if solid_outside(y, z, 0, end.x) {
                    return true;
                }
            }
        }
    }
    if anchors.sides {
        for y in 0..=end.y {
            if solid_outside(y, 0, 0, end.x) || solid_outside(y, end.z, 0, end.x) {
                return true;
            }
            for z in 0..=end.z {
                if solid_outside(y, z, 0, 0) || solid_outside(y, z, end.x, end.x) {
                    return true;
                }
            }
        }
    }
    false
}

/// The index of the first solid cell of the grid outside the box from `low`
/// through `high`, in grid order.
fn first_outside(grid: &Grid, (low, high): (Coord, Coord)) -> Option<usize> {
    let dims = grid.dims();
    let cells = grid.cells();
    let width = dims.x as usize;
    let before = grid.index_of(Coord {
        x: 0,
        y: low.y,
        z: low.z,
    });
    if let Some(found) = cells.get(..before).and_then(first_solid) {
        return Some(found);
    }
    for z in low.z..dims.z {
        for y in 0..dims.y {
            let row = grid.index_of(Coord { x: 0, y, z });
            if row < before {
                continue;
            }
            let inside = (low.y..=high.y).contains(&y) && (low.z..=high.z).contains(&z);
            let parts = if inside {
                [(0, low.x as usize), (high.x as usize + 1, width)]
            } else {
                [(0, width), (width, width)]
            };
            for (from, to) in parts {
                let found = cells
                    .get(row + from..row + to)
                    .and_then(first_solid)
                    .map(|offset| row + from + offset);
                if found.is_some() {
                    return found;
                }
            }
        }
    }
    None
}

/// One bit a cell of a grid.
struct CellBits(Vec<u64>);

impl CellBits {
    /// No bit set, for a grid of `cells` cells.
    fn new(cells: usize) -> Self {
        Self(vec![0; cells.div_ceil(64)])
    }

    /// Whether the bit of a cell is set.
    fn holds(&self, cell: usize) -> bool {
        self.0
            .get(cell / 64)
            .is_some_and(|word| word & (1 << (cell % 64)) != 0)
    }

    /// Sets the bit of a cell.
    fn set(&mut self, cell: usize) {
        if let Some(word) = self.0.get_mut(cell / 64) {
            *word |= 1 << (cell % 64);
        }
    }
}

/// Cells a search for the way from one group to another may visit for each
/// cell of the margin the groups were found in.
const JOIN_BUDGET_PER_MARGIN: usize = 5000;

/// Whether every group that reaches the outermost layer of the box they were
/// found in is joined to the group `kept` by cells outside the box.
///
/// The cells that held are flooded from each such group, through the box and
/// outside it, until a cell of `kept` is met. Most groups are the leg of a
/// table or the end of a beam that the box cut off from the floor or wall
/// it stands on just outside, and meet it after a few cells. False when a
/// group is not joined to `kept`, and also when the flood has visited more
/// cells than the margin allows without finding out.
fn joined_outside(
    grid: &Grid,
    held: &RowsWithout<'_>,
    groups: &[Component],
    reaches: &[bool],
    kept: usize,
    margin: u32,
) -> bool {
    let dims = grid.dims();
    let count = dims.volume();
    let (width, layer) = (dims.x as usize, dims.x as usize * dims.y as usize);
    let mut target = CellBits::new(count);
    for run in &groups[kept].runs {
        for cell in run.start..run.start + run.len {
            target.set(cell);
        }
    }
    let mut visited = CellBits::new(count);
    let mut budget = margin as usize * JOIN_BUDGET_PER_MARGIN;
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for (index, group) in groups.iter().enumerate() {
        if !reaches[index] || index == kept {
            continue;
        }
        if group
            .runs
            .first()
            .is_some_and(|run| visited.holds(run.start))
        {
            continue;
        }
        queue.clear();
        for run in &group.runs {
            for cell in run.start..run.start + run.len {
                visited.set(cell);
                queue.push_back(cell);
            }
        }
        let mut met = false;
        'flood: while let Some(cell) = queue.pop_front() {
            let at = grid.coord_of(cell);
            let beside = [
                (at.x > 0).then(|| cell - 1),
                (at.x + 1 < dims.x).then(|| cell + 1),
                (at.y > 0).then(|| cell - width),
                (at.y + 1 < dims.y).then(|| cell + width),
                (at.z > 0).then(|| cell - layer),
                (at.z + 1 < dims.z).then(|| cell + layer),
            ];
            for next in beside.into_iter().flatten() {
                if target.holds(next) {
                    met = true;
                    break 'flood;
                }
                if visited.holds(next) {
                    continue;
                }
                let place = grid.coord_of(next);
                let solid = held
                    .row(dims, place.y, place.z, place.x, place.x)
                    .is_some_and(|cells| cells.first().is_some_and(|&id| id != 0));
                if !solid {
                    continue;
                }
                if budget == 0 {
                    return false;
                }
                budget -= 1;
                visited.set(next);
                queue.push_back(next);
            }
        }
        if !met {
            return false;
        }
    }
    true
}

/// Finds the groups a fracture leaves by looking only around the failed
/// cells, for a grid whose cells were all joined before.
///
/// The box of the failed cells is grown by a margin, and the groups of what
/// is left inside it are found. A group that does not reach the outermost
/// layer of the box lies wholly inside it and has come loose. The outermost
/// layer is outside the failed cells, and every cell further out was joined
/// to the rest through a cell of that layer or was never beside the failed
/// cells at all; so when the groups that reach that layer are one group, or
/// are found to be joined outside the box, they and all that lies outside the
/// box are one group, the one the source keeps.
///
/// When that is not found out, a larger margin is tried, and then a larger
/// one still. `None` when no margin tells: when the box became the whole
/// grid, when no group reaches the outermost layer, when two that do are not
/// joined or the search for their join gave up, and when the group that
/// stays would not clearly be the one a search of the whole grid retains.
fn solid_around(
    grid: &Grid,
    held: &RowsWithout<'_>,
    failed: (Coord, Coord),
    anchors: Anchors,
    dynamic_source: bool,
) -> Option<Around> {
    AROUND_MARGINS
        .into_iter()
        .find_map(|margin| solid_within(grid, held, failed, margin, (anchors, dynamic_source)))
}

/// Looks for the groups a fracture leaves in the box of the failed cells
/// grown by `margin` cells, as [`solid_around`] describes.
fn solid_within(
    grid: &Grid,
    held: &RowsWithout<'_>,
    (failed_low, failed_high): (Coord, Coord),
    margin: u32,
    (anchors, dynamic_source): (Anchors, bool),
) -> Option<Around> {
    let dims = grid.dims();
    let end = Coord {
        x: dims.x - 1,
        y: dims.y - 1,
        z: dims.z - 1,
    };
    let low = Coord {
        x: failed_low.x.saturating_sub(margin),
        y: failed_low.y.saturating_sub(margin),
        z: failed_low.z.saturating_sub(margin),
    };
    let high = Coord {
        x: (failed_high.x + margin).min(end.x),
        y: (failed_high.y + margin).min(end.y),
        z: (failed_high.z + margin).min(end.z),
    };
    if low == (Coord { x: 0, y: 0, z: 0 }) && high == end {
        return None;
    }
    let mut groups = components(dims, held, (low, high), anchors);
    let reaches_out = |group: &Component| {
        group.runs.iter().any(|run| {
            let first = grid.coord_of(run.start);
            let last = first.x + run.len as u32 - 1;
            (first.y == low.y && low.y > 0)
                || (first.y == high.y && high.y < end.y)
                || (first.z == low.z && low.z > 0)
                || (first.z == high.z && high.z < end.z)
                || (first.x == low.x && low.x > 0)
                || (last == high.x && high.x < end.x)
        })
    };
    let reaches: Vec<bool> = groups.iter().map(reaches_out).collect();
    let kept = (0..groups.len())
        .filter(|&index| reaches[index])
        .max_by_key(|&index| (groups[index].count, usize::MAX - index))?;
    let others = reaches.iter().filter(|&&reaching| reaching).count() > 1;
    if others && !joined_outside(grid, held, &groups, &reaches, kept, margin) {
        return None;
    }
    let merged = || {
        groups
            .iter()
            .zip(&reaches)
            .filter(|&(_, &reaching)| reaching)
            .map(|(group, _)| group)
    };
    let kept_count: usize = merged().map(Component::len).sum();
    let kept_anchored =
        merged().any(|group| group.anchored) || anchored_outside(grid, (low, high), anchors);
    let kept_first = merged()
        .filter_map(|group| group.runs.first())
        .map(|run| run.start)
        .min()
        .unwrap_or(usize::MAX);
    let loose = || {
        groups
            .iter()
            .zip(&reaches)
            .filter(|&(_, &reaching)| !reaching)
            .map(|(group, _)| group)
    };
    let prefers_anchored = !dynamic_source && kept_anchored;
    if !dynamic_source && !kept_anchored && loose().any(|group| group.anchored) {
        return None;
    }
    let rival = loose()
        .filter(|group| !prefers_anchored || group.anchored)
        .map(Component::len)
        .max()
        .unwrap_or(0);
    if kept_count <= rival {
        return None;
    }

    let first = first_outside(grid, (low, high)).map_or(kept_first, |found| found.min(kept_first));
    let loose_runs: Vec<Run> = loose()
        .flat_map(|group| group.runs.iter().copied())
        .collect();
    let stays = &mut groups[kept];
    stays.runs = Vec::new();
    stays.count = kept_count;
    stays.min = Coord { x: 0, y: 0, z: 0 };
    stays.max = end;
    stays.anchored = kept_anchored;
    let mut ordered: Vec<(usize, bool, Component)> = groups
        .into_iter()
        .enumerate()
        .filter(|&(index, _)| index == kept || !reaches[index])
        .map(|(index, group)| {
            let start = if index == kept {
                first
            } else {
                group.runs.first().map_or(usize::MAX, |run| run.start)
            };
            (start, index == kept, group)
        })
        .collect();
    ordered.sort_by_key(|&(start, _, _)| start);
    let retained = ordered.iter().position(|&(_, is_kept, _)| is_kept)?;
    Some(Around {
        solid: ordered.into_iter().map(|(_, _, group)| group).collect(),
        retained,
        loose: loose_runs,
    })
}

/// Picks the solid group that stays in the source body: the largest anchored
/// group, or the largest group when the source is dynamic or nothing is
/// anchored.
fn retained_group(solid: &[Component], dynamic_source: bool) -> Option<usize> {
    let mut retained: Option<usize> = None;
    for (index, component) in solid.iter().enumerate() {
        let eligible = dynamic_source || component.anchored;
        let larger = retained.is_none_or(|best| {
            solid
                .get(best)
                .is_some_and(|current| component.len() > current.len())
        });
        if eligible && larger {
            retained = Some(index);
        }
    }
    retained.or_else(|| {
        let mut largest: Option<usize> = None;
        for (index, component) in solid.iter().enumerate() {
            let larger = largest.is_none_or(|best| {
                solid
                    .get(best)
                    .is_some_and(|current| component.len() > current.len())
            });
            if larger {
                largest = Some(index);
            }
        }
        largest
    })
}

/// The mass of the cells of `runs` in kilograms, from the source palette.
fn mass_of(grid: &Grid, runs: &[Run]) -> f32 {
    let volume = VOXEL_SIZE_METERS.powf(3.0);
    let mut mass = 0.0;
    for run in runs {
        for index in run.start..run.start + run.len {
            let material = grid.cells().get(index).copied().unwrap_or(0);
            let density = grid
                .palette()
                .get(usize::from(material))
                .map_or(0.0, |entry| entry.density);
            mass += select_max(density, 0.001) * volume;
        }
    }
    mass
}

/// A run while groups are being joined.
#[derive(Clone, Copy, Debug)]
struct Link {
    /// The x of the first cell.
    first: u32,
    /// One past the x of the last cell.
    end: u32,
    /// The row of the run.
    y: u32,
    /// The layer of the run.
    z: u32,
    /// A run of the same group that comes no later in grid order; itself for
    /// the first run of a group.
    parent: u32,
}

/// The first run of the group a run belongs to, shortening the path to it.
fn root_of(links: &mut [Link], mut run: u32) -> u32 {
    loop {
        let parent = links[run as usize].parent;
        if parent == run {
            return run;
        }
        let above = links[parent as usize].parent;
        links[run as usize].parent = above;
        run = above;
    }
}

/// Joins the groups of two runs under the one that comes first in grid order.
fn join(links: &mut [Link], a: u32, b: u32) {
    let (a, b) = (root_of(links, a), root_of(links, b));
    if a < b {
        links[b as usize].parent = a;
    } else if b < a {
        links[a as usize].parent = b;
    }
}

/// Joins the runs of one row, `row`, with the runs of an earlier row,
/// `earlier`, wherever two share an x. Both are ranges of `links`.
fn join_rows(links: &mut [Link], row: (usize, usize), earlier: (usize, usize)) {
    let (mut current, mut before) = (row.0, earlier.0);
    while current < row.1 && before < earlier.1 {
        let (a, b) = (links[current], links[before]);
        if a.first < b.end && b.first < a.end {
            join(links, current as u32, before as u32);
        }
        if a.end <= b.end {
            current += 1;
        } else {
            before += 1;
        }
    }
}

/// Where a search for groups reads the cells of a grid from, a row at a time.
trait Rows {
    /// The cells from `first` through `last` along x of the row `y`, `z` of a
    /// grid of `dims`; none where the source holds no such cells.
    fn row(&self, dims: Dims, y: u32, z: u32, first: u32, last: u32) -> Option<&[u8]>;
}

impl Rows for [u8] {
    /// The cells of a grid stored whole, x fastest, then y, then z.
    fn row(&self, dims: Dims, y: u32, z: u32, first: u32, last: u32) -> Option<&[u8]> {
        let start = (z as usize * dims.y as usize + y as usize) * dims.x as usize;
        self.get(start + first as usize..=start + last as usize)
    }
}

/// The cells of a grid with the cells that failed taken out, without a copy
/// of the grid: only the rows that cross the box of the failed cells are
/// copied and changed, and every other row is read from the grid itself.
struct RowsWithout<'a> {
    /// The cells of the grid.
    cells: &'a [u8],
    /// The lowest corner of the box of the failed cells.
    low: Coord,
    /// The highest corner of the box of the failed cells.
    high: Coord,
    /// The whole rows that cross the box, row by row, layer by layer, with
    /// the failed cells cleared.
    changed: Vec<u8>,
}

impl<'a> RowsWithout<'a> {
    /// Copies the rows of `grid` that cross the box from `low` through `high`
    /// and clears the failed cells in them.
    fn new(grid: &'a Grid, failed: &[FailedCell], (low, high): (Coord, Coord)) -> Self {
        let dims = grid.dims();
        let cells = grid.cells();
        let width = dims.x as usize;
        let across = (high.y - low.y + 1) as usize;
        let mut changed = Vec::with_capacity(width * across * (high.z - low.z + 1) as usize);
        for z in low.z..=high.z {
            for y in low.y..=high.y {
                let start = grid.index_of(Coord { x: 0, y, z });
                changed.extend_from_slice(cells.get(start..start + width).unwrap_or(&[]));
            }
        }
        for cell in failed {
            let row = (cell.coord.z - low.z) as usize * across + (cell.coord.y - low.y) as usize;
            if let Some(slot) = changed.get_mut(row * width + cell.coord.x as usize) {
                *slot = 0;
            }
        }
        Self {
            cells,
            low,
            high,
            changed,
        }
    }
}

impl Rows for RowsWithout<'_> {
    /// A changed row where the row crosses the box, the grid's own elsewhere.
    fn row(&self, dims: Dims, y: u32, z: u32, first: u32, last: u32) -> Option<&[u8]> {
        let inside =
            (self.low.y..=self.high.y).contains(&y) && (self.low.z..=self.high.z).contains(&z);
        if !inside {
            return self.cells.row(dims, y, z, first, last);
        }
        let across = (self.high.y - self.low.y + 1) as usize;
        let row = (z - self.low.z) as usize * across + (y - self.low.y) as usize;
        let start = row * dims.x as usize;
        self.changed
            .get(start + first as usize..=start + last as usize)
    }
}

/// The failed cells alone, as the cells of the box around them: one where a
/// cell failed and zero elsewhere.
struct BoxOf {
    /// The lowest corner of the box.
    low: Coord,
    /// The highest corner of the box.
    high: Coord,
    /// The cells of the box, x fastest, then y, then z.
    marks: Vec<u8>,
}

impl BoxOf {
    /// Marks the failed cells in the box from `low` through `high`.
    fn new(failed: &[FailedCell], (low, high): (Coord, Coord)) -> Self {
        let size = [
            (high.x - low.x + 1) as usize,
            (high.y - low.y + 1) as usize,
            (high.z - low.z + 1) as usize,
        ];
        let mut marks = vec![0u8; size[0] * size[1] * size[2]];
        for cell in failed {
            let index = (cell.coord.x - low.x) as usize
                + size[0]
                    * ((cell.coord.y - low.y) as usize + size[1] * (cell.coord.z - low.z) as usize);
            if let Some(mark) = marks.get_mut(index) {
                *mark = 1;
            }
        }
        Self { low, high, marks }
    }
}

impl Rows for BoxOf {
    /// The marks of a row of the box; none outside it.
    fn row(&self, _dims: Dims, y: u32, z: u32, first: u32, last: u32) -> Option<&[u8]> {
        let inside = (self.low.y..=self.high.y).contains(&y)
            && (self.low.z..=self.high.z).contains(&z)
            && first >= self.low.x
            && last <= self.high.x;
        if !inside {
            return None;
        }
        let width = (self.high.x - self.low.x + 1) as usize;
        let across = (self.high.y - self.low.y + 1) as usize;
        let start = ((z - self.low.z) as usize * across + (y - self.low.y) as usize) * width;
        self.marks
            .get(start + (first - self.low.x) as usize..=start + (last - self.low.x) as usize)
    }
}

/// Cuts the rows of a box of the grid into runs of the cells of `cells` that
/// are not zero, and returns them with where each row's runs start: one entry
/// a row of the box, layer by layer, and one more at the end.
fn cut_runs<R: Rows + ?Sized>(
    dims: Dims,
    cells: &R,
    (low, high): (Coord, Coord),
) -> (Vec<Link>, Vec<usize>) {
    let mut links: Vec<Link> = Vec::new();
    let mut rows = Vec::new();
    for z in low.z..=high.z {
        for y in low.y..=high.y {
            rows.push(links.len());
            let Some(row) = cells.row(dims, y, z, low.x, high.x) else {
                continue;
            };
            let mut x = 0;
            while let Some(skip) = first_solid(&row[x..]) {
                let first = x + skip;
                let end = first_empty(&row[first..]).map_or(row.len(), |length| first + length);
                let run = links.len() as u32;
                links.push(Link {
                    first: low.x + first as u32,
                    end: low.x + end as u32,
                    y,
                    z,
                    parent: run,
                });
                x = end;
            }
        }
    }
    rows.push(links.len());
    (links, rows)
}

/// What holds a group of cells in place.
#[derive(Clone, Copy, Debug)]
struct Anchors {
    /// The layer at or below which a cell anchors its group; negative for
    /// none.
    below: i32,
    /// Whether a cell on a vertical face of the grid anchors its group.
    sides: bool,
}

impl Anchors {
    /// Nothing is anchored.
    const NONE: Self = Self {
        below: -1,
        sides: false,
    };

    /// Whether a run of a grid of extent `dims` anchors its group.
    fn hold(self, dims: Dims, link: &Link) -> bool {
        let low = i64::from(link.y) <= i64::from(self.below);
        let side = self.sides
            && (link.first == 0 || link.end == dims.x || link.z == 0 || link.z + 1 == dims.z);
        low || side
    }
}

/// Finds the face-connected groups among the cells of `cells` that are not
/// zero, inside the box from `low` through `high`, in the order of their
/// first cells. A group is anchored when one of its cells is held by
/// `anchors`.
fn components<R: Rows + ?Sized>(
    dims: Dims,
    cells: &R,
    (low, high): (Coord, Coord),
    anchors: Anchors,
) -> Vec<Component> {
    if dims.x == 0 || low.x > high.x || low.y > high.y || low.z > high.z {
        return Vec::new();
    }
    let (mut links, rows) = cut_runs(dims, cells, (low, high));
    let across = (high.y - low.y + 1) as usize;
    for row in 0..rows.len() - 1 {
        let current = (rows[row], rows[row + 1]);
        if row % across > 0 {
            join_rows(&mut links, current, (rows[row - 1], rows[row]));
        }
        if row >= across {
            join_rows(
                &mut links,
                current,
                (rows[row - across], rows[row - across + 1]),
            );
        }
    }

    let width = dims.x as usize;
    let mut group_of = vec![u32::MAX; links.len()];
    let mut result: Vec<Component> = Vec::new();
    for run in 0..links.len() {
        let root = root_of(&mut links, run as u32) as usize;
        let link = links[run];
        let (first, last) = (
            Coord {
                x: link.first,
                y: link.y,
                z: link.z,
            },
            Coord {
                x: link.end - 1,
                y: link.y,
                z: link.z,
            },
        );
        if group_of[root] == u32::MAX {
            group_of[root] = result.len() as u32;
            result.push(Component {
                runs: Vec::new(),
                count: 0,
                min: first,
                max: last,
                anchored: false,
                mass: 0.0,
                piece: None,
            });
        }
        let component = &mut result[group_of[root] as usize];
        let len = (link.end - link.first) as usize;
        component.runs.push(Run {
            start: (link.z as usize * dims.y as usize + link.y as usize) * width
                + link.first as usize,
            len,
        });
        component.count += len;
        component.min = lowest(component.min, first);
        component.max = highest(component.max, last);
        component.anchored = component.anchored || anchors.hold(dims, &link);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::default_material;
    use crate::damage::{Hole, ImpactParams};
    use crate::grid::CellBox;
    use std::collections::VecDeque;
    use voxel_math::{Transform, Vec3};

    /// The groups of a grid found the plain way: a flood from every cell not
    /// yet reached, as sorted cell lists in the order of their first cells.
    fn flooded(dims: Dims, cells: &[u8]) -> Vec<Vec<usize>> {
        let (dx, dy, dz) = (dims.x as usize, dims.y as usize, dims.z as usize);
        let mut seen = vec![false; cells.len()];
        let mut groups = Vec::new();
        for start in 0..cells.len() {
            if cells[start] == 0 || seen[start] {
                continue;
            }
            let mut group = Vec::new();
            let mut pending = VecDeque::from([start]);
            seen[start] = true;
            while let Some(index) = pending.pop_front() {
                group.push(index);
                let (x, y, z) = (index % dx, (index / dx) % dy, index / (dx * dy));
                let mut visit = |next: usize| {
                    if cells[next] != 0 && !seen[next] {
                        seen[next] = true;
                        pending.push_back(next);
                    }
                };
                if x > 0 {
                    visit(index - 1);
                }
                if x + 1 < dx {
                    visit(index + 1);
                }
                if y > 0 {
                    visit(index - dx);
                }
                if y + 1 < dy {
                    visit(index + dx);
                }
                if z > 0 {
                    visit(index - dx * dy);
                }
                if z + 1 < dz {
                    visit(index + dx * dy);
                }
            }
            group.sort_unstable();
            groups.push(group);
        }
        groups
    }

    /// The cells of a component, in grid order.
    fn cells_of(component: &Component) -> Vec<usize> {
        component
            .runs
            .iter()
            .flat_map(|run| run.start..run.start + run.len)
            .collect()
    }

    /// Bits that look random, from a counter.
    fn scramble(value: u32) -> u32 {
        let mut state = value.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
        state ^= state >> 15;
        state = state.wrapping_mul(0x2C1B_3C6D);
        state ^ (state >> 13)
    }

    #[test]
    fn runs_group_cells_as_a_flood_does() {
        let dims = Dims { x: 9, y: 7, z: 6 };
        let whole = (Coord { x: 0, y: 0, z: 0 }, Coord { x: 8, y: 6, z: 5 });
        for fill in [20, 45, 60, 85] {
            for round in 0..40u32 {
                let cells: Vec<u8> = (0..dims.volume() as u32)
                    .map(|index| u8::from(scramble(index + round * 1000 + fill) % 100 < fill))
                    .collect();
                let found = components(
                    dims,
                    cells.as_slice(),
                    whole,
                    Anchors {
                        below: 0,
                        sides: false,
                    },
                );
                let expected = flooded(dims, &cells);
                assert_eq!(found.len(), expected.len(), "fill {fill} round {round}");
                for (component, group) in found.iter().zip(&expected) {
                    assert_eq!(&cells_of(component), group);
                    assert_eq!(component.len(), group.len());
                    let lowest_row = group.iter().map(|index| (index / 9) % 7).min();
                    assert_eq!(component.anchored(), lowest_row == Some(0));
                    assert_eq!(component.min().y as usize, lowest_row.unwrap_or(0));
                }
            }
        }
    }

    /// How many cells of a grid are solid.
    fn solid_cells(grid: &Grid) -> usize {
        grid.cells().iter().filter(|cell| **cell != 0).count()
    }

    /// A grid of one material with a pillar standing on a floor.
    fn pillar() -> Grid {
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let Ok(mut grid) = Grid::new(Dims { x: 5, y: 8, z: 5 }, Vec3::ZERO, &palette) else {
            panic!("the grid should be valid");
        };
        let floor = CellBox {
            min: Coord { x: 0, y: 0, z: 0 },
            max: Coord { x: 4, y: 0, z: 4 },
        };
        assert!(grid.fill(floor, 140).is_ok());
        let shaft = CellBox {
            min: Coord { x: 2, y: 1, z: 2 },
            max: Coord { x: 2, y: 7, z: 2 },
        };
        assert!(grid.fill(shaft, 140).is_ok());
        grid
    }

    #[test]
    fn a_pillar_hit_in_the_middle_loses_its_top() {
        let mut grid = pillar();
        let mut damage = Damage::new(&grid);
        let params = ImpactParams {
            radius: 0.06,
            falloff_radius: 0.05,
            fixed_step_seconds: 1.0 / 60.0,
        };
        damage.add_impact(
            &grid,
            &Transform::IDENTITY,
            Vec3::new(0.25, 0.45, 0.25),
            1.0e9,
            &params,
        );
        let Some(mut fracture) = Fracture::analyze(&grid, &damage, 0, false, false) else {
            panic!("the pillar should break");
        };
        assert_eq!(fracture.failed_cells().len(), 1);
        assert_eq!(fracture.failed_cells()[0].coord, Coord { x: 2, y: 4, z: 2 });
        let solid = fracture.groups(Group::Solid);
        assert_eq!(solid.len(), 2);
        assert_eq!(fracture.retained(), Some(0));
        assert_eq!(solid[0].len(), 25 + 3);
        assert_eq!(solid[1].len(), 3);
        assert_eq!(solid[1].min(), Coord { x: 2, y: 5, z: 2 });
        assert!(!solid[1].anchored());
        let top = fracture.groups_mut(Group::Solid)[1].take_piece();
        assert_eq!(top.as_ref().map(solid_cells), Some(3));
        assert!(fracture.groups(Group::Failed).is_empty());
        assert!(fracture.failed_mass().abs() < 1e-6);
        fracture.retain_in(&mut grid);
        assert_eq!(solid_cells(&grid), 28);
        assert_eq!(grid.get(Coord { x: 2, y: 3, z: 2 }), Ok(140));
        assert_eq!(grid.get(Coord { x: 2, y: 6, z: 2 }), Ok(0));
    }

    #[test]
    fn stress_below_strength_breaks_nothing() {
        let grid = pillar();
        let mut damage = Damage::new(&grid);
        assert!(Fracture::analyze(&grid, &damage, 0, false, false).is_none());
        let params = ImpactParams {
            radius: 0.06,
            falloff_radius: 0.05,
            fixed_step_seconds: 1.0 / 60.0,
        };
        damage.add_impact(
            &grid,
            &Transform::IDENTITY,
            Vec3::new(0.25, 0.45, 0.25),
            1.0e-6,
            &params,
        );
        assert!(Fracture::analyze(&grid, &damage, 0, false, false).is_none());
    }

    /// A solid block of plaster, `side` cells a side.
    fn block(side: u32) -> Grid {
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let dims = Dims {
            x: side,
            y: side,
            z: side,
        };
        let Ok(grid) = Grid::from_cells(dims, Vec3::ZERO, &palette, vec![100; dims.volume()])
        else {
            panic!("the grid should be valid");
        };
        grid
    }

    /// A hole in the middle of a block leaves the block, pulverises the rim
    /// of the hole and the cracks, and breaks the rest into several chunks.
    #[test]
    fn a_hole_leaves_cracked_debris_inside_a_rim_of_dust() {
        let mut grid = block(48);
        let whole = solid_cells(&grid);
        let mut damage = Damage::new(&grid);
        damage.add_hole(
            &grid,
            &Transform::IDENTITY,
            &Hole {
                point: Vec3::new(2.4, 2.4, 2.4),
                soft_radius: 1.6,
                medium_radius: 0.0,
                hard_radius: 0.0,
            },
        );
        let Some(mut fracture) = Fracture::analyze(&grid, &damage, 0, false, false) else {
            panic!("the block should break");
        };
        let failed = fracture.failed_cells().len();
        assert_eq!(fracture.groups(Group::Solid).len(), 1);
        assert_eq!(fracture.retained(), Some(0));
        let chunks = fracture.groups(Group::Failed);
        assert!(chunks.len() >= 4, "{} chunks", chunks.len());
        let debris: usize = chunks.iter().map(Component::len).sum();
        assert!(debris > failed / 4, "{debris} of {failed}");
        assert!(debris < failed * 9 / 10, "{debris} of {failed}");
        let mass: f32 = chunks.iter().map(Component::mass).sum();
        assert!((mass - debris as f32 * 1.2).abs() < 0.01 * mass);
        assert!((fracture.failed_mass() - mass).abs() < 1e-3 * mass);
        let pieces: usize = fracture
            .groups_mut(Group::Failed)
            .iter_mut()
            .filter_map(Component::take_piece)
            .map(|piece| solid_cells(&piece))
            .sum();
        assert_eq!(pieces, debris);
        fracture.retain_in(&mut grid);
        assert_eq!(solid_cells(&grid), whole - failed);
    }

    /// The same hole cracks the same way every time.
    #[test]
    fn a_fracture_is_repeatable() {
        let found: Vec<Vec<usize>> = (0..2)
            .map(|_| {
                let grid = block(32);
                let mut damage = Damage::new(&grid);
                damage.add_hole(
                    &grid,
                    &Transform::IDENTITY,
                    &Hole {
                        point: Vec3::new(1.6, 1.6, 1.6),
                        soft_radius: 1.2,
                        medium_radius: 0.0,
                        hard_radius: 0.0,
                    },
                );
                let Some(fracture) = Fracture::analyze(&grid, &damage, 0, false, false) else {
                    panic!("the block should break");
                };
                fracture
                    .groups(Group::Failed)
                    .iter()
                    .map(Component::len)
                    .collect()
            })
            .collect();
        assert!(!found[0].is_empty());
        assert_eq!(found[0], found[1]);
    }

    /// A hard hit breaks a ball out of a block: its heart comes away as
    /// debris and its rim is pulverised.
    #[test]
    fn an_impact_pulverises_its_rim() {
        let grid = block(24);
        let mut damage = Damage::new(&grid);
        let params = ImpactParams {
            radius: 0.5,
            falloff_radius: 0.5,
            fixed_step_seconds: 1.0 / 60.0,
        };
        damage.add_impact(
            &grid,
            &Transform::IDENTITY,
            Vec3::new(1.2, 1.2, 1.2),
            1.0e9,
            &params,
        );
        let Some(fracture) = Fracture::analyze(&grid, &damage, 0, false, false) else {
            panic!("the block should break");
        };
        let failed = fracture.failed_cells().len();
        let debris: usize = fracture
            .groups(Group::Failed)
            .iter()
            .map(Component::len)
            .sum();
        assert!(debris > 0);
        assert!(debris < failed / 2, "{debris} of {failed}");
    }

    /// A grid of one material with a floor, a pillar from the floor up to a
    /// roof, and a roof that reaches the faces of the grid on every side.
    fn roofed() -> Grid {
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let Ok(mut grid) = Grid::new(Dims { x: 5, y: 8, z: 5 }, Vec3::ZERO, &palette) else {
            panic!("the grid should be valid");
        };
        let floor = CellBox {
            min: Coord { x: 0, y: 0, z: 0 },
            max: Coord { x: 4, y: 0, z: 4 },
        };
        assert!(grid.fill(floor, 140).is_ok());
        let shaft = CellBox {
            min: Coord { x: 2, y: 1, z: 2 },
            max: Coord { x: 2, y: 6, z: 2 },
        };
        assert!(grid.fill(shaft, 140).is_ok());
        let roof = CellBox {
            min: Coord { x: 0, y: 7, z: 0 },
            max: Coord { x: 4, y: 7, z: 4 },
        };
        assert!(grid.fill(roof, 140).is_ok());
        grid
    }

    /// The fracture of the roofed grid with its pillar cut through at y 4.
    fn undercut(grid: &Grid, anchor_sides: bool) -> Fracture {
        let mut damage = Damage::new(grid);
        let params = ImpactParams {
            radius: 0.06,
            falloff_radius: 0.05,
            fixed_step_seconds: 1.0 / 60.0,
        };
        damage.add_impact(
            grid,
            &Transform::IDENTITY,
            Vec3::new(0.25, 0.45, 0.25),
            1.0e9,
            &params,
        );
        let Some(fracture) = Fracture::analyze(grid, &damage, 0, anchor_sides, false) else {
            panic!("the pillar should break");
        };
        fracture
    }

    #[test]
    fn a_group_reaching_a_side_is_loose_without_side_anchors() {
        let mut grid = roofed();
        let mut fracture = undercut(&grid, false);
        let solid = fracture.groups(Group::Solid);
        assert_eq!(solid.len(), 2);
        assert!(solid[0].anchored());
        assert_eq!(solid[1].min(), Coord { x: 0, y: 5, z: 0 });
        assert_eq!(solid[1].len(), 25 + 2);
        assert!(!solid[1].anchored());
        assert_eq!(fracture.retained(), Some(0));
        let roof = fracture.groups_mut(Group::Solid)[1].take_piece();
        assert_eq!(roof.as_ref().map(solid_cells), Some(27));
        fracture.retain_in(&mut grid);
        assert_eq!(grid.get(Coord { x: 0, y: 7, z: 0 }), Ok(0));
    }

    #[test]
    fn a_group_reaching_a_side_is_anchored_with_side_anchors() {
        let grid = roofed();
        let fracture = undercut(&grid, true);
        let solid = fracture.groups(Group::Solid);
        assert_eq!(solid.len(), 2);
        assert!(solid[0].anchored());
        assert!(solid[1].anchored());
        assert!(fracture.groups(Group::Failed).is_empty());
    }

    #[test]
    fn each_side_face_anchors_and_the_inside_does_not() {
        let dims = Dims { x: 5, y: 4, z: 5 };
        let whole = (Coord { x: 0, y: 0, z: 0 }, Coord { x: 4, y: 3, z: 4 });
        let sides = Anchors {
            below: -1,
            sides: true,
        };
        let cell = |x: usize, y: usize, z: usize| {
            let mut cells = vec![0u8; dims.volume()];
            cells[(z * 4 + y) * 5 + x] = 1;
            cells
        };
        for (x, y, z) in [(0, 2, 2), (4, 2, 2), (2, 2, 0), (2, 2, 4)] {
            let found = components(dims, cell(x, y, z).as_slice(), whole, sides);
            assert_eq!(found.len(), 1);
            assert!(found[0].anchored(), "{x} {y} {z}");
            let plain = components(dims, cell(x, y, z).as_slice(), whole, Anchors::NONE);
            assert!(!plain[0].anchored(), "{x} {y} {z}");
        }
        for (x, y, z) in [(2, 0, 2), (2, 3, 2), (1, 1, 3)] {
            let found = components(dims, cell(x, y, z).as_slice(), whole, sides);
            assert!(!found[0].anchored(), "{x} {y} {z}");
        }
    }

    /// Reading a row eight cells at a time finds the same first solid and
    /// first empty cell as reading it a cell at a time, wherever they lie in
    /// a word and whatever the length of the row.
    #[test]
    fn rows_are_scanned_the_same_a_word_at_a_time() {
        for length in 0..40usize {
            for marked in 0..=length {
                let mut solid = vec![0u8; length];
                let mut empty = vec![200u8; length];
                if marked < length {
                    solid[marked] = 1;
                    empty[marked] = 0;
                }
                let expected = (marked < length).then_some(marked);
                assert_eq!(first_solid(&solid), expected, "{length} {marked}");
                assert_eq!(first_empty(&empty), expected, "{length} {marked}");
                if marked + 3 < length {
                    solid[marked + 3] = 255;
                    empty[marked + 3] = 0;
                    assert_eq!(first_solid(&solid), expected);
                    assert_eq!(first_empty(&empty), expected);
                }
            }
        }
        let mixed: [u8; 18] = [0, 0, 7, 7, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 3];
        let dims = Dims { x: 18, y: 1, z: 1 };
        let whole = (Coord { x: 0, y: 0, z: 0 }, Coord { x: 17, y: 0, z: 0 });
        let (links, rows) = cut_runs(dims, mixed.as_slice(), whole);
        let runs: Vec<(u32, u32)> = links.iter().map(|link| (link.first, link.end)).collect();
        assert_eq!(runs, [(2, 4), (5, 14), (17, 18)]);
        assert_eq!(rows, [0, 3]);
    }

    /// A grid of scattered cells of which only the largest group is kept, so
    /// every cell is joined to every other.
    fn joined_grid(seed: u32) -> Grid {
        let dims = Dims {
            x: 70,
            y: 64,
            z: 60,
        };
        let whole = (
            Coord { x: 0, y: 0, z: 0 },
            Coord {
                x: 69,
                y: 63,
                z: 59,
            },
        );
        let scattered: Vec<u8> = (0..dims.volume() as u32)
            .map(|index| {
                if scramble(index ^ seed.wrapping_mul(7919)) % 100 < 70 {
                    140
                } else {
                    0
                }
            })
            .collect();
        let groups = components(dims, scattered.as_slice(), whole, Anchors::NONE);
        let mut cells = vec![0u8; dims.volume()];
        if let Some(largest) = groups.iter().max_by_key(|group| group.len()) {
            for run in &largest.runs {
                cells[run.start..run.start + run.len].fill(140);
            }
        }
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let Ok(grid) = Grid::from_cells(dims, Vec3::ZERO, &palette, cells) else {
            panic!("the grid should be valid");
        };
        grid
    }

    /// Looking for loose pieces around the failed cells alone finds what a
    /// search of the whole grid finds: the same groups in the same order, the
    /// same retained group, the same pieces and the same cells left in the
    /// source, whatever is anchored and wherever the grid is hit.
    #[test]
    fn looking_around_the_failed_cells_finds_the_same_groups() {
        let mut looked_around = 0;
        for seed in 0..240u32 {
            let searched = joined_grid(seed);
            let mut around = searched.clone();
            around.mark_connected();
            let point = Vec3::new(
                (scramble(seed) % 70) as f32 * 0.1,
                (scramble(seed + 1000) % 64) as f32 * 0.1,
                (scramble(seed + 2000) % 60) as f32 * 0.1,
            );
            let params = ImpactParams {
                radius: 0.15 + (seed % 4) as f32 * 0.07,
                falloff_radius: 0.2,
                fixed_step_seconds: 1.0 / 60.0,
            };
            let anchor_below = if seed % 3 == 0 { -1 } else { 1 };
            let (sides, dynamic) = (seed % 5 == 0, seed % 4 == 1);
            let mut fractures = Vec::new();
            for grid in [&searched, &around] {
                let mut damage = Damage::new(grid);
                damage.add_impact(grid, &Transform::IDENTITY, point, 4.0e9, &params);
                fractures.push(Fracture::analyze(
                    grid,
                    &damage,
                    anchor_below,
                    sides,
                    dynamic,
                ));
            }
            let (Some(local), Some(full)) = (fractures.pop().flatten(), fractures.pop().flatten())
            else {
                continue;
            };
            assert!(full.cleared.is_none());
            if local.cleared.is_none() {
                continue;
            }
            looked_around += 1;
            assert_eq!(local.failed_cells(), full.failed_cells(), "seed {seed}");
            assert_eq!(local.retained(), full.retained(), "seed {seed}");
            assert_eq!(local.solid.len(), full.solid.len(), "seed {seed}");
            for (index, (found, expected)) in local.solid.iter().zip(&full.solid).enumerate() {
                assert_eq!(found.anchored(), expected.anchored(), "seed {seed} {index}");
                if full.retained() == Some(index) {
                    continue;
                }
                assert_eq!(found.runs, expected.runs, "seed {seed} group {index}");
                assert_eq!(found.min(), expected.min());
                assert_eq!(found.max(), expected.max());
                assert_eq!(
                    found.piece.as_ref().map(Grid::cells),
                    expected.piece.as_ref().map(Grid::cells)
                );
            }
            let (mut left, mut right) = (around.clone(), searched.clone());
            local.retain_in(&mut left);
            full.retain_in(&mut right);
            assert_eq!(left.cells(), right.cells(), "seed {seed}");
            assert!(left.is_connected() && right.is_connected());
        }
        assert!(looked_around > 20, "only {looked_around} looked around");
    }
}
