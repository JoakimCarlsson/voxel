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

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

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
    /// The runs to clear from the source: the failed cells and the pieces
    /// that came loose. The runs of the retained group are not kept.
    cleared: Vec<Run>,
    /// Whether the groups were looked for around the failed cells alone.
    #[cfg(test)]
    around: bool,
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
    /// [`Group::Failed`] groups. A group of fewer than [`CRUMB_CELLS`] cells
    /// that would leave the source, whether its cells failed or held, is
    /// pulverised as well: a crumb costs a body as much as a chunk does and
    /// is not seen.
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
        let cells = grid.cells();
        let dims = grid.dims();
        let mut failed_cells = Vec::new();
        let mut debris = Vec::new();
        for (coord, mark) in damage.marked(grid) {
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
            failed_cells.push(FailedCell { coord, material });
            if !dust {
                debris.push(FailedCell { coord, material });
            }
        }
        if failed_cells.is_empty() {
            return None;
        }
        crack(&mut debris, failed_cells.len());
        let sites = sites_of(&failed_cells);
        let held = RowsWithout::new(grid, &failed_cells);
        let anchors = Anchors {
            below: anchor_below,
            sides: anchor_sides,
        };
        let mut failed = debris_groups(dims, &debris, &sites);
        failed.retain(|group| group.count >= CRUMB_CELLS);

        let around = if grid.is_connected() || dims.volume() >= LOOK_AROUND_CELLS {
            solid_around(grid, &held, &sites, anchors, dynamic_source)
        } else {
            None
        };
        let looked_around = around.is_some();
        let (solid, retained, loose) = match around {
            Some(found) => (found.solid, Some(found.retained), found.loose),
            None => {
                let whole = Coord {
                    x: dims.x.saturating_sub(1),
                    y: dims.y.saturating_sub(1),
                    z: dims.z.saturating_sub(1),
                };
                let (solid, retained) = SEARCH.with_borrow_mut(|search| {
                    let bounds = (Coord { x: 0, y: 0, z: 0 }, whole);
                    let mut solid = label(dims, &held, bounds, anchors, search);
                    let retained = retained_group(&solid, dynamic_source);
                    let skip = retained.filter(|&kept| solid[kept].count >= CRUMB_CELLS);
                    fill_runs(dims, search, &mut solid, skip);
                    (solid, retained)
                });
                let mut loose: Vec<Run> = solid
                    .iter()
                    .enumerate()
                    .filter(|&(index, _)| Some(index) != retained)
                    .flat_map(|(_, group)| group.runs.iter().copied())
                    .collect();
                loose.sort_unstable_by_key(|run| run.start);
                (solid, retained, loose)
            }
        };
        let mut cleared = loose;
        cleared.extend(runs_of(grid, &failed_cells));
        let whole_known = dynamic_source && !looked_around;
        let (solid, retained) =
            pulverise_crumbs(grid, solid, (retained, whole_known), &mut failed_cells);
        let mut fracture = Self {
            failed_cells,
            solid,
            failed,
            retained,
            failed_mass: 0.0,
            cleared,
            #[cfg(test)]
            around: looked_around,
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
        if self.retained.is_none() {
            return;
        }
        source.clear_runs(&self.cleared);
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

/// Cells below which a group that leaves its source is pulverised instead of
/// becoming a piece.
pub const CRUMB_CELLS: usize = 5;

/// Pulverises the crumbs among the groups that held: every group of fewer
/// than [`CRUMB_CELLS`] cells other than the retained one is taken out of
/// `solid` and its cells are added to `failed`, which stays in grid order.
/// With `retained_too`, which needs the runs of the retained group, a
/// retained group that small goes as well and nothing is retained: what is
/// left of a loose body is then a crumb itself. Returns the groups left and
/// the index of the retained one among them.
fn pulverise_crumbs(
    grid: &Grid,
    solid: Vec<Component>,
    (retained, retained_too): (Option<usize>, bool),
    failed: &mut Vec<FailedCell>,
) -> (Vec<Component>, Option<usize>) {
    let crumb = |index: usize, group: &Component| {
        (retained_too || retained != Some(index)) && group.count < CRUMB_CELLS
    };
    if !solid
        .iter()
        .enumerate()
        .any(|(index, group)| crumb(index, group))
    {
        return (solid, retained);
    }
    let cells = grid.cells();
    let mut kept = Vec::with_capacity(solid.len());
    let mut kept_retained = None;
    for (index, group) in solid.into_iter().enumerate() {
        if crumb(index, &group) {
            for run in &group.runs {
                for cell in run.start..run.start + run.len {
                    failed.push(FailedCell {
                        coord: grid.coord_of(cell),
                        material: cells.get(cell).copied().unwrap_or(0),
                    });
                }
            }
            continue;
        }
        if retained == Some(index) {
            kept_retained = Some(kept.len());
        }
        kept.push(group);
    }
    failed.sort_unstable_by_key(|cell| grid.index_of(cell.coord));
    (kept, kept_retained)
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

/// A box of cells, from its lowest corner through its highest.
type Site = (Coord, Coord);

/// Cells two failed cells may lie apart on every axis and still be taken as
/// one site: twice the first margin a site is grown by, so that two sites
/// are told apart only when their grown boxes stay apart.
const SITE_GAP: u32 = 12;

/// Most sites the failed cells of a fracture are told apart into.
const MAXIMUM_SITES: usize = 16;

/// Whether a cell lies in a box.
const fn holds(site: &Site, at: Coord) -> bool {
    let (low, high) = site;
    low.x <= at.x
        && at.x <= high.x
        && low.y <= at.y
        && at.y <= high.y
        && low.z <= at.z
        && at.z <= high.z
}

/// Whether two boxes lie within `gap` cells of each other on every axis.
/// Boxes that overlap or touch lie within one cell.
const fn within(a: &Site, b: &Site, gap: u32) -> bool {
    a.0.x <= b.1.x + gap
        && b.0.x <= a.1.x + gap
        && a.0.y <= b.1.y + gap
        && b.0.y <= a.1.y + gap
        && a.0.z <= b.1.z + gap
        && b.0.z <= a.1.z + gap
}

/// The number of cells of a box.
const fn cells_in(site: &Site) -> usize {
    let (low, high) = site;
    (high.x - low.x + 1) as usize * (high.y - low.y + 1) as usize * (high.z - low.z + 1) as usize
}

/// Unites the boxes that lie within `gap` cells of each other, until none
/// do. `tags` holds a list for each box, and a united box gets the lists of
/// the boxes it was made of, one after another.
fn unite_near(sites: &mut Vec<Site>, tags: &mut Vec<Vec<usize>>, gap: u32) {
    let mut first = 0;
    while first < sites.len() {
        let mut united = false;
        let mut other = first + 1;
        while other < sites.len() {
            if within(&sites[first], &sites[other], gap) {
                let taken = sites.remove(other);
                sites[first] = (
                    lowest(sites[first].0, taken.0),
                    highest(sites[first].1, taken.1),
                );
                let mut moved = tags.remove(other);
                tags[first].append(&mut moved);
                united = true;
            } else {
                other += 1;
            }
        }
        first = if united { 0 } else { first + 1 };
    }
}

/// The boxes around the failed cells, one for each site: failed cells within
/// [`SITE_GAP`] of each other on every axis are one site, so no two boxes
/// lie that near. A body hit in several places in one step is then searched
/// around each hit and not across everything between them. There are at
/// most [`MAXIMUM_SITES`] boxes; further sites join the box that grows least.
fn sites_of(failed: &[FailedCell]) -> Vec<Site> {
    let mut sites: Vec<Site> = Vec::new();
    for cell in failed {
        let at = (cell.coord, cell.coord);
        let index = match sites.iter().position(|site| within(site, &at, SITE_GAP)) {
            Some(index) => index,
            None if sites.len() < MAXIMUM_SITES => {
                sites.push(at);
                continue;
            }
            None => (0..sites.len())
                .min_by_key(|&index| {
                    let site = sites[index];
                    let grown = (lowest(site.0, cell.coord), highest(site.1, cell.coord));
                    cells_in(&grown) - cells_in(&site)
                })
                .unwrap_or(0),
        };
        let site = sites[index];
        sites[index] = (lowest(site.0, cell.coord), highest(site.1, cell.coord));
    }
    let mut tags = vec![Vec::new(); sites.len()];
    unite_near(&mut sites, &mut tags, SITE_GAP);
    sites
}

/// The groups of the failed cells that come away as debris, in the order of
/// their first cells. `sites` are the boxes of the failed cells; no group
/// spans two of them, so the groups are found a box at a time.
fn debris_groups(dims: Dims, debris: &[FailedCell], sites: &[Site]) -> Vec<Component> {
    let mut groups = Vec::new();
    let mut inside: Vec<FailedCell> = Vec::new();
    for site in sites {
        inside.clear();
        inside.extend(debris.iter().filter(|cell| holds(site, cell.coord)));
        if inside.is_empty() {
            continue;
        }
        let broken = BoxOf::new(&inside, *site);
        groups.extend(components(dims, &broken, *site, Anchors::NONE));
    }
    if sites.len() > 1 {
        groups.sort_by_key(|group| group.runs.first().map_or(usize::MAX, |run| run.start));
    }
    groups
}

/// Hands `visit` the stretches of the cells from `first` through `last` of
/// the row `y`, `z` that lie in none of the boxes, in ascending order, until
/// it returns true; returns whether it did.
fn uncovered(
    sites: &[Site],
    (y, z): (u32, u32),
    (first, last): (u32, u32),
    visit: &mut impl FnMut(u32, u32) -> bool,
) -> bool {
    let mut cover = [(0_u32, 0_u32); MAXIMUM_SITES];
    let mut count = 0;
    let crossing = sites
        .iter()
        .filter(|(low, high)| low.y <= y && y <= high.y && low.z <= z && z <= high.z);
    for ((low, high), slot) in crossing.zip(&mut cover) {
        *slot = (low.x, high.x);
        count += 1;
    }
    let cover = &mut cover[..count];
    cover.sort_unstable();
    let mut from = first;
    for &(low, high) in cover.iter() {
        if low > from && from <= last && visit(from, (low - 1).min(last)) {
            return true;
        }
        from = from.max(high.saturating_add(1));
    }
    from <= last && visit(from, last)
}

/// Whether a solid cell outside every box of `sites` anchors what it belongs
/// to.
fn anchored_outside(grid: &Grid, sites: &[Site], anchors: Anchors) -> bool {
    let dims = grid.dims();
    let cells = grid.cells();
    let solid_outside = |y: u32, z: u32, first: u32, last: u32| {
        let row = grid.index_of(Coord { x: 0, y, z });
        uncovered(sites, (y, z), (first, last), &mut |from, to| {
            cells
                .get(row + from as usize..=row + to as usize)
                .is_some_and(|part| first_solid(part).is_some())
        })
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

/// The index of the first solid cell of the grid outside every box of
/// `sites`, in grid order.
fn first_outside(grid: &Grid, sites: &[Site]) -> Option<usize> {
    let dims = grid.dims();
    let cells = grid.cells();
    let Some((layer, across)) = sites.iter().map(|(low, _)| (low.z, low.y)).min() else {
        return first_solid(cells);
    };
    let before = grid.index_of(Coord {
        x: 0,
        y: across,
        z: layer,
    });
    if let Some(found) = cells.get(..before).and_then(first_solid) {
        return Some(found);
    }
    for z in layer..dims.z {
        for y in 0..dims.y {
            let row = grid.index_of(Coord { x: 0, y, z });
            if row < before {
                continue;
            }
            let mut found = None;
            uncovered(sites, (y, z), (0, dims.x - 1), &mut |from, to| {
                found = cells
                    .get(row + from as usize..=row + to as usize)
                    .and_then(first_solid)
                    .map(|offset| row + from as usize + offset);
                found.is_some()
            });
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

/// Cells one page of a [`CellBits`] holds a bit for.
const PAGE_CELLS: usize = 4096;

/// One bit a cell of a grid, kept in pages that are made when a bit of them
/// is first set: marking a few thousand cells of a grid of millions costs
/// those cells and a small table, not a bit for every cell of the grid.
#[derive(Clone, Debug)]
pub(crate) struct CellBits {
    /// For each page of the grid, one more than the place of its words in
    /// `words`, counted in pages; zero for a page with no bit set.
    pages: Vec<u32>,
    /// The words of the pages made so far, one page after another.
    words: Vec<u64>,
}

impl CellBits {
    /// No bit set, for a grid of `cells` cells.
    pub(crate) fn new(cells: usize) -> Self {
        Self {
            pages: vec![0; cells.div_ceil(PAGE_CELLS)],
            words: Vec::new(),
        }
    }

    /// Whether the bit of a cell is set.
    pub(crate) fn holds(&self, cell: usize) -> bool {
        let Some(page) = self
            .pages
            .get(cell / PAGE_CELLS)
            .and_then(|&page| (page as usize).checked_sub(1))
        else {
            return false;
        };
        self.words
            .get(page * (PAGE_CELLS / 64) + cell % PAGE_CELLS / 64)
            .is_some_and(|word| word & (1 << (cell % 64)) != 0)
    }

    /// Sets the bit of a cell.
    pub(crate) fn set(&mut self, cell: usize) {
        let Some(slot) = self.pages.get_mut(cell / PAGE_CELLS) else {
            return;
        };
        if *slot == 0 {
            self.words.resize(self.words.len() + PAGE_CELLS / 64, 0);
            *slot = u32::try_from(self.words.len() / (PAGE_CELLS / 64)).unwrap_or(0);
        }
        let page = *slot as usize - 1;
        if let Some(word) = self
            .words
            .get_mut(page * (PAGE_CELLS / 64) + cell % PAGE_CELLS / 64)
        {
            *word |= 1 << (cell % 64);
        }
    }
}

/// Cells a search for the way from one group to another may visit for each
/// cell of the margin the groups were found in.
const JOIN_BUDGET_PER_MARGIN: usize = 5000;

/// Cells of a grid for each cell the searches of one fracture for the ways
/// between groups may visit together at most: a search of the whole grid
/// reads its rows a word at a time and costs far less a cell than the flood
/// does, so floods that visit more have cost more than the search they stand
/// in for.
const JOIN_BUDGET_SHARE: usize = 256;

/// Whether, in every box of `sites`, the groups that reach its outermost
/// layer are joined to each other by cells outside the boxes. `groups` are
/// the groups of all the boxes, `homes` the box each was found in and
/// `reaches` whether each reaches the outermost layer of its box. No two
/// boxes touch.
///
/// That is all it takes for what reaches the layers and what lies outside
/// the boxes to be one group: a way between two cells of it that ran through
/// failed cells entered a box by a cell of its outermost layer and left it
/// by another, and those two are then joined some other way. The groups of
/// two boxes need not be joined to each other by a flood: they were before
/// anything failed.
///
/// Inside a box its groups are apart, so a way from one group to another
/// leaves the box through a cell of its outermost layer and comes back into
/// a box through another. The cells that held are therefore flooded outside
/// the boxes alone, from the cells a group has in that layer, until the
/// flood comes back to a cell the largest group of the box has there; a
/// group it comes back to on the way is taken in whole, by the cells it has
/// in the layer, without a walk through it. The flood goes on from the cells
/// nearest the boxes first, since a way from one group to another seldom
/// strays far from them. Most groups are the leg of a table or the end of a
/// beam that a box cut off from the floor or wall it stands on just outside,
/// and meet it after a few cells. Returns the first box in which a group is
/// not joined to the largest of that box, or in which a flood has visited
/// more cells than the margin of the box, from `margins`, allows without
/// finding out; nothing when the groups of every box are joined.
fn joined_outside(
    grid: &Grid,
    held: &RowsWithout<'_>,
    (groups, homes): (&[Component], &[usize]),
    reaches: &[bool],
    (sites, margins): (&[Site], &[u32]),
) -> Option<usize> {
    let dims = grid.dims();
    let count = dims.volume();
    let (width, layer) = (dims.x as usize, dims.x as usize * dims.y as usize);
    let raw = grid.cells();
    let in_box = |at: Coord| sites.iter().any(|site| holds(site, at));
    let edge_cells = |index: usize, visit: &mut dyn FnMut(usize)| {
        let (low, high) = sites[homes[index]];
        for run in &groups[index].runs {
            let first = grid.coord_of(run.start);
            let last = run.start + run.len - 1;
            if first.y == low.y || first.y == high.y || first.z == low.z || first.z == high.z {
                (run.start..=last).for_each(&mut *visit);
                continue;
            }
            if first.x == low.x {
                visit(run.start);
            }
            if first.x as usize + run.len - 1 == high.x as usize && last != run.start {
                visit(last);
            }
        }
    };
    let owner = |cell: usize| {
        groups.iter().position(|group| {
            let at = group
                .runs
                .partition_point(|run| run.start + run.len <= cell);
            group.runs.get(at).is_some_and(|run| run.start <= cell)
        })
    };
    let outside = |at: Coord| {
        let beyond = |value: u32, first: u32, last: u32| {
            first.saturating_sub(value) + value.saturating_sub(last)
        };
        sites
            .iter()
            .map(|(low, high)| {
                beyond(at.x, low.x, high.x)
                    + beyond(at.y, low.y, high.y)
                    + beyond(at.z, low.z, high.z)
            })
            .min()
            .unwrap_or(0)
    };
    let mut queue: BinaryHeap<Reverse<(u32, u64, usize)>> = BinaryHeap::new();
    let mut pushed = 0_u64;
    let mut left = count / JOIN_BUDGET_SHARE;
    for (home, &margin) in margins.iter().enumerate() {
        let members: Vec<usize> = (0..groups.len())
            .filter(|&index| homes[index] == home && reaches[index])
            .collect();
        let Some(&kept) = members
            .iter()
            .max_by_key(|&&index| (groups[index].count, usize::MAX - index))
        else {
            continue;
        };
        if members.len() < 2 {
            continue;
        }
        let mut target = CellBits::new(count);
        edge_cells(kept, &mut |cell| target.set(cell));
        let mut visited = CellBits::new(count);
        let mut taken = vec![false; groups.len()];
        let mut budget = (margin as usize * JOIN_BUDGET_PER_MARGIN).min(left);
        left -= budget;
        for &index in &members {
            if index == kept || taken[index] {
                continue;
            }
            queue.clear();
            taken[index] = true;
            edge_cells(index, &mut |cell| {
                visited.set(cell);
                pushed += 1;
                queue.push(Reverse((0, pushed, cell)));
            });
            let mut met = false;
            'flood: while let Some(Reverse((_, _, cell))) = queue.pop() {
                let at = grid.coord_of(cell);
                let inside = sites.iter().find(|site| holds(site, at));
                let beside = [
                    (at.x > 0).then(|| (cell - 1, Coord { x: at.x - 1, ..at })),
                    (at.x + 1 < dims.x).then(|| (cell + 1, Coord { x: at.x + 1, ..at })),
                    (at.y > 0).then(|| (cell - width, Coord { y: at.y - 1, ..at })),
                    (at.y + 1 < dims.y).then(|| (cell + width, Coord { y: at.y + 1, ..at })),
                    (at.z > 0).then(|| (cell - layer, Coord { z: at.z - 1, ..at })),
                    (at.z + 1 < dims.z).then(|| (cell + layer, Coord { z: at.z + 1, ..at })),
                ];
                for (next, place) in beside.into_iter().flatten() {
                    if raw.get(next).is_none_or(|&id| id == 0) {
                        continue;
                    }
                    let enters = match inside {
                        Some(site) if holds(site, place) => continue,
                        Some(_) => false,
                        None => in_box(place),
                    };
                    if enters && target.holds(next) {
                        met = true;
                        break 'flood;
                    }
                    if visited.holds(next) {
                        continue;
                    }
                    let solid = !enters
                        || held
                            .row(dims, place.y, place.z, place.x, place.x)
                            .is_some_and(|cells| cells.first().is_some_and(|&id| id != 0));
                    if !solid {
                        continue;
                    }
                    if enters {
                        visited.set(next);
                        let Some(found) = owner(next).filter(|&found| !taken[found]) else {
                            continue;
                        };
                        if found == kept {
                            met = true;
                            break 'flood;
                        }
                        taken[found] = true;
                        edge_cells(found, &mut |edge| {
                            if edge != next && !visited.holds(edge) {
                                visited.set(edge);
                                pushed += 1;
                                queue.push(Reverse((0, pushed, edge)));
                            }
                        });
                        pushed += 1;
                        queue.push(Reverse((0, pushed, next)));
                        continue;
                    }
                    if budget == 0 {
                        return Some(home);
                    }
                    budget -= 1;
                    visited.set(next);
                    pushed += 1;
                    queue.push(Reverse((outside(place), pushed, next)));
                }
            }
            if !met {
                return Some(home);
            }
        }
        left += budget;
    }
    None
}

/// Finds the groups a fracture leaves by looking only around the failed
/// cells, for a grid whose cells were all joined before. `sites` are the
/// boxes of the failed cells.
///
/// Each box is grown by a margin, and the groups of what is left inside it
/// are found. A group that does not reach the outermost layer of its box
/// lies wholly inside it and has come loose. The outermost layer is outside
/// the failed cells, and every cell further out was joined to the rest
/// through a cell of such a layer or was never beside the failed cells at
/// all; so when the groups that reach those layers are one group, or are
/// found to be joined outside the boxes, they and all that lies outside the
/// boxes are one group, the one the source keeps.
///
/// When that is not found out, larger margins are tried, at most
/// [`AROUND_ROUNDS`] times. A box in which the groups could not be shown to
/// be joined is grown alone, so a hit beside something that hangs by a long
/// way round does not widen the search around every other hit of the step.
/// `None` when no margin tells: when the boxes are too large a share of the
/// grid, when no group reaches an outermost layer, when two that do are not
/// joined or the search for their join gave up, and when the group that
/// stays would not clearly be the one a search of the whole grid retains.
/// The caller then searches the whole grid, so a floor cut off from the rest
/// of a building falls however large the building is.
fn solid_around(
    grid: &Grid,
    held: &RowsWithout<'_>,
    sites: &[Site],
    anchors: Anchors,
    dynamic_source: bool,
) -> Option<Around> {
    let mut steps = vec![0_usize; sites.len()];
    for _ in 0..AROUND_ROUNDS {
        let margins: Vec<u32> = steps.iter().map(|&step| AROUND_MARGINS[step]).collect();
        let unjoined = match solid_within(grid, held, (sites, &margins), (anchors, dynamic_source))
        {
            Ok(found) => return Some(found),
            Err(unjoined) => unjoined,
        };
        if unjoined.is_empty() {
            break;
        }
        let mut exhausted = false;
        for site in unjoined {
            steps[site] += 1;
            if steps[site] >= AROUND_MARGINS.len() {
                steps[site] = AROUND_MARGINS.len() - 1;
                exhausted = true;
            }
        }
        if exhausted {
            break;
        }
    }
    None
}

/// Times the boxes of a fracture are searched with some of them grown before
/// the whole grid is searched instead.
const AROUND_ROUNDS: usize = 4;

/// Cells of a grid from which a fracture looks for the groups around the
/// failed cells first even when the grid does not remember being one group:
/// a search of a whole building is worth sparing whenever the boxes tell.
const LOOK_AROUND_CELLS: usize = 1 << 22;

/// The share of a grid the boxes may be together, as one in this many, for
/// the groups to be looked for in the boxes alone: larger boxes cost about
/// what a search of the whole grid costs, which then needs no flood to tell
/// what stays.
const AROUND_SHARE: usize = 4;

/// Looks for the groups a fracture leaves in the boxes of the failed cells,
/// each grown by its margin of `margins`, as [`solid_around`] describes.
/// Grown boxes that overlap or touch are united first.
///
/// # Errors
///
/// The sites whose box holds groups that could not be shown to be joined,
/// which are worth a larger margin on their own; no sites when nothing can
/// be told for another reason, such as boxes that are together more than one
/// in [`AROUND_SHARE`] of the grid.
fn solid_within(
    grid: &Grid,
    held: &RowsWithout<'_>,
    (sites, margins): (&[Site], &[u32]),
    (anchors, dynamic_source): (Anchors, bool),
) -> Result<Around, Vec<usize>> {
    let dims = grid.dims();
    let end = Coord {
        x: dims.x - 1,
        y: dims.y - 1,
        z: dims.z - 1,
    };
    let mut grown: Vec<Site> = sites
        .iter()
        .zip(margins)
        .map(|(&(low, high), &margin)| {
            (
                Coord {
                    x: low.x.saturating_sub(margin),
                    y: low.y.saturating_sub(margin),
                    z: low.z.saturating_sub(margin),
                },
                Coord {
                    x: (high.x + margin).min(end.x),
                    y: (high.y + margin).min(end.y),
                    z: (high.z + margin).min(end.z),
                },
            )
        })
        .collect();
    let mut members: Vec<Vec<usize>> = (0..sites.len()).map(|site| vec![site]).collect();
    unite_near(&mut grown, &mut members, 1);
    let reach: Vec<u32> = members
        .iter()
        .map(|sites| sites.iter().map(|&site| margins[site]).max().unwrap_or(0))
        .collect();
    let cells_within: usize = grown.iter().map(cells_in).sum();
    if cells_within * AROUND_SHARE > dims.volume() {
        return Err(Vec::new());
    }
    let mut groups: Vec<Component> = Vec::new();
    let mut homes: Vec<usize> = Vec::new();
    let mut reaches: Vec<bool> = Vec::new();
    for (home, &(low, high)) in grown.iter().enumerate() {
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
        for group in components(dims, held, (low, high), anchors) {
            reaches.push(reaches_out(&group));
            homes.push(home);
            groups.push(group);
        }
    }
    let kept = (0..groups.len())
        .filter(|&index| reaches[index])
        .max_by_key(|&index| (groups[index].count, usize::MAX - index))
        .ok_or_else(Vec::new)?;
    if let Some(home) = joined_outside(grid, held, (&groups, &homes), &reaches, (&grown, &reach)) {
        return Err(std::mem::take(&mut members[home]));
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
        merged().any(|group| group.anchored) || anchored_outside(grid, &grown, anchors);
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
        return Err(Vec::new());
    }
    let rival = loose()
        .filter(|group| !prefers_anchored || group.anchored)
        .map(Component::len)
        .max()
        .unwrap_or(0);
    if kept_count <= rival {
        return Err(Vec::new());
    }

    let first = first_outside(grid, &grown).map_or(kept_first, |found| found.min(kept_first));
    let loose_runs: Vec<Run> = {
        let mut runs: Vec<Run> = loose()
            .flat_map(|group| group.runs.iter().copied())
            .collect();
        runs.sort_unstable_by_key(|run| run.start);
        runs
    };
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
    let retained = ordered
        .iter()
        .position(|&(_, is_kept, _)| is_kept)
        .ok_or_else(Vec::new)?;
    Ok(Around {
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
/// Runs that already point at the same run are of one group, which is what
/// most pairs in a solid shape are after their first rows.
fn join(links: &mut [Link], a: u32, b: u32) {
    if links[a as usize].parent == links[b as usize].parent {
        return;
    }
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
/// of the grid: only the rows that hold a failed cell are copied and
/// changed, and every other row is read from the grid itself.
struct RowsWithout<'a> {
    /// The cells of the grid.
    cells: &'a [u8],
    /// The rows that hold a failed cell, each as its row within its layer
    /// plus the rows of the layers before it, in ascending order.
    rows: Vec<usize>,
    /// Those rows whole, one after another in the order of `rows`, with the
    /// failed cells cleared.
    changed: Vec<u8>,
}

impl<'a> RowsWithout<'a> {
    /// Copies the rows of `grid` that hold a cell of `failed`, which is in
    /// grid order, and clears the failed cells in them.
    fn new(grid: &'a Grid, failed: &[FailedCell]) -> Self {
        let dims = grid.dims();
        let cells = grid.cells();
        let width = dims.x as usize;
        let mut rows: Vec<usize> = Vec::new();
        let mut changed: Vec<u8> = Vec::new();
        for cell in failed {
            let row = cell.coord.z as usize * dims.y as usize + cell.coord.y as usize;
            if rows.last() != Some(&row) {
                rows.push(row);
                let start = row * width;
                changed.extend_from_slice(cells.get(start..start + width).unwrap_or(&[]));
            }
            let at = (rows.len() - 1) * width + cell.coord.x as usize;
            if let Some(slot) = changed.get_mut(at) {
                *slot = 0;
            }
        }
        Self {
            cells,
            rows,
            changed,
        }
    }
}

impl Rows for RowsWithout<'_> {
    /// A changed row where the row holds a failed cell, the grid's own
    /// elsewhere.
    fn row(&self, dims: Dims, y: u32, z: u32, first: u32, last: u32) -> Option<&[u8]> {
        let row = z as usize * dims.y as usize + y as usize;
        let known = self
            .rows
            .first()
            .zip(self.rows.last())
            .is_some_and(|(&lowest, &highest)| lowest <= row && row <= highest);
        let Some(place) = known.then(|| self.rows.binary_search(&row).ok()).flatten() else {
            return self.cells.row(dims, y, z, first, last);
        };
        let start = place * dims.x as usize;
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

/// The buffers of a search for groups. A thread keeps its own between
/// searches, so the search of a grid of millions of cells, which cuts it
/// into hundreds of thousands of runs, allocates nothing once they have
/// grown.
#[derive(Default)]
struct Search {
    /// The runs of the box searched, row by row, layer by layer.
    links: Vec<Link>,
    /// Where the runs of each row of the box start in `links`: one entry a
    /// row, layer by layer, and one more at the end.
    rows: Vec<usize>,
    /// The group of each run, as an index into the groups found.
    owners: Vec<u32>,
}

thread_local! {
    /// The buffers the searches of this thread share.
    static SEARCH: RefCell<Search> = RefCell::new(Search::default());
}

/// Cuts the rows of a box of the grid into runs of the cells of `cells` that
/// are not zero, into `links`, with where each row's runs start in `rows`:
/// one entry a row of the box, layer by layer, and one more at the end.
fn cut_runs<R: Rows + ?Sized>(
    dims: Dims,
    cells: &R,
    (low, high): (Coord, Coord),
    links: &mut Vec<Link>,
    rows: &mut Vec<usize>,
) {
    links.clear();
    rows.clear();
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
/// first cells, without their runs: each group has its count, its bounds and
/// whether it is anchored, which is when one of its cells is held by
/// `anchors`. The runs and the group of each stay in `search` for
/// [`fill_runs`].
fn label<R: Rows + ?Sized>(
    dims: Dims,
    cells: &R,
    (low, high): (Coord, Coord),
    anchors: Anchors,
    search: &mut Search,
) -> Vec<Component> {
    search.links.clear();
    search.owners.clear();
    if dims.x == 0 || low.x > high.x || low.y > high.y || low.z > high.z {
        return Vec::new();
    }
    cut_runs(
        dims,
        cells,
        (low, high),
        &mut search.links,
        &mut search.rows,
    );
    let (links, rows) = (&mut search.links, &search.rows);
    let across = (high.y - low.y + 1) as usize;
    for row in 0..rows.len() - 1 {
        let current = (rows[row], rows[row + 1]);
        if row % across > 0 {
            join_rows(links, current, (rows[row - 1], rows[row]));
        }
        if row >= across {
            join_rows(links, current, (rows[row - across], rows[row - across + 1]));
        }
    }

    search.owners.resize(links.len(), u32::MAX);
    let mut result: Vec<Component> = Vec::new();
    for run in 0..links.len() {
        let root = root_of(links, run as u32) as usize;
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
        if search.owners[root] == u32::MAX {
            search.owners[root] = result.len() as u32;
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
        let owner = search.owners[root];
        search.owners[run] = owner;
        let component = &mut result[owner as usize];
        component.count += (link.end - link.first) as usize;
        component.min = lowest(component.min, first);
        component.max = highest(component.max, last);
        component.anchored = component.anchored || anchors.hold(dims, &link);
    }
    result
}

/// Gives the groups [`label`] found their runs, in grid order, except the
/// group `skip`: the group a source keeps is most of a large grid, and
/// nothing reads its runs.
fn fill_runs(dims: Dims, search: &Search, groups: &mut [Component], skip: Option<usize>) {
    let width = dims.x as usize;
    for (link, &owner) in search.links.iter().zip(&search.owners) {
        if skip == Some(owner as usize) {
            continue;
        }
        if let Some(group) = groups.get_mut(owner as usize) {
            group.runs.push(Run {
                start: (link.z as usize * dims.y as usize + link.y as usize) * width
                    + link.first as usize,
                len: (link.end - link.first) as usize,
            });
        }
    }
}

/// Finds the face-connected groups among the cells of `cells` that are not
/// zero, inside the box from `low` through `high`, in the order of their
/// first cells, each with its runs. A group is anchored when one of its
/// cells is held by `anchors`.
fn components<R: Rows + ?Sized>(
    dims: Dims,
    cells: &R,
    bounds: (Coord, Coord),
    anchors: Anchors,
) -> Vec<Component> {
    SEARCH.with_borrow_mut(|search| {
        let mut groups = label(dims, cells, bounds, anchors, search);
        fill_runs(dims, search, &mut groups, None);
        groups
    })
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

    /// The fracture of the pillar hit at the layer `layer` of its shaft.
    fn hit_pillar(grid: &Grid, layer: u32) -> Fracture {
        let mut damage = Damage::new(grid);
        let params = ImpactParams {
            radius: 0.06,
            falloff_radius: 0.05,
            fixed_step_seconds: 1.0 / 60.0,
        };
        damage.add_impact(
            grid,
            &Transform::IDENTITY,
            Vec3::new(0.25, (layer as f32 + 0.5) * 0.1, 0.25),
            1.0e9,
            &params,
        );
        let Some(fracture) = Fracture::analyze(grid, &damage, 0, false, false) else {
            panic!("the pillar should break");
        };
        fracture
    }

    #[test]
    fn a_pillar_hit_low_loses_its_top() {
        let mut grid = pillar();
        let mut fracture = hit_pillar(&grid, 2);
        assert_eq!(fracture.failed_cells().len(), 1);
        assert_eq!(fracture.failed_cells()[0].coord, Coord { x: 2, y: 2, z: 2 });
        let solid = fracture.groups(Group::Solid);
        assert_eq!(solid.len(), 2);
        assert_eq!(fracture.retained(), Some(0));
        assert_eq!(solid[0].len(), 25 + 1);
        assert_eq!(solid[1].len(), 5);
        assert_eq!(solid[1].min(), Coord { x: 2, y: 3, z: 2 });
        assert!(!solid[1].anchored());
        let top = fracture.groups_mut(Group::Solid)[1].take_piece();
        assert_eq!(top.as_ref().map(solid_cells), Some(5));
        assert!(fracture.groups(Group::Failed).is_empty());
        assert!(fracture.failed_mass().abs() < 1e-6);
        fracture.retain_in(&mut grid);
        assert_eq!(solid_cells(&grid), 26);
        assert_eq!(grid.get(Coord { x: 2, y: 1, z: 2 }), Ok(140));
        assert_eq!(grid.get(Coord { x: 2, y: 6, z: 2 }), Ok(0));
    }

    /// A top of fewer cells than a crumb is pulverised with the cell that
    /// failed instead of coming away as a piece.
    #[test]
    fn a_crumb_is_pulverised() {
        let mut grid = pillar();
        let fracture = hit_pillar(&grid, 4);
        let failed: Vec<u32> = fracture
            .failed_cells()
            .iter()
            .map(|cell| cell.coord.y)
            .collect();
        assert_eq!(failed, [4, 5, 6, 7]);
        assert_eq!(fracture.groups(Group::Solid).len(), 1);
        assert_eq!(fracture.retained(), Some(0));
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

    /// A roof on a pillar in a grid of [`LOOK_AROUND_CELLS`] cells falls
    /// when the pillar is cut far below it, though it reaches out of the box
    /// searched around the cut.
    #[test]
    fn a_huge_grid_drops_a_roof_cut_off_far_from_the_cut() {
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let dims = Dims {
            x: 128,
            y: 256,
            z: 128,
        };
        assert!(dims.volume() >= LOOK_AROUND_CELLS);
        let Ok(mut grid) = Grid::new(dims, Vec3::ZERO, &palette) else {
            panic!("the grid should be valid");
        };
        let boxes = [
            (
                Coord { x: 0, y: 0, z: 0 },
                Coord {
                    x: 127,
                    y: 0,
                    z: 127,
                },
            ),
            (
                Coord { x: 64, y: 1, z: 64 },
                Coord {
                    x: 64,
                    y: 254,
                    z: 64,
                },
            ),
            (
                Coord { x: 0, y: 255, z: 0 },
                Coord {
                    x: 127,
                    y: 255,
                    z: 127,
                },
            ),
        ];
        for (min, max) in boxes {
            assert!(grid.fill(CellBox { min, max }, 140).is_ok());
        }
        let mut damage = Damage::new(&grid);
        let params = ImpactParams {
            radius: 0.06,
            falloff_radius: 0.05,
            fixed_step_seconds: 1.0 / 60.0,
        };
        damage.add_impact(
            &grid,
            &Transform::IDENTITY,
            Vec3::new(6.45, 2.05, 6.45),
            1.0e9,
            &params,
        );
        let Some(fracture) = Fracture::analyze(&grid, &damage, 0, false, false) else {
            panic!("the pillar should break");
        };
        let solid = fracture.groups(Group::Solid);
        assert_eq!(solid.len(), 2);
        assert_eq!(fracture.retained(), Some(0));
        assert!(solid[0].anchored());
        assert!(!solid[1].anchored());
        assert_eq!(solid[1].max().y, 255);
        fracture.retain_in(&mut grid);
        assert_eq!(grid.get(Coord { x: 0, y: 255, z: 0 }), Ok(0));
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
        let (mut links, mut rows) = (Vec::new(), Vec::new());
        cut_runs(dims, mixed.as_slice(), whole, &mut links, &mut rows);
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
                for hit in 0..seed % 3 {
                    let elsewhere = Vec3::new(
                        (scramble(seed + 3000 + hit) % 70) as f32 * 0.1,
                        (scramble(seed + 4000 + hit) % 64) as f32 * 0.1,
                        (scramble(seed + 5000 + hit) % 60) as f32 * 0.1,
                    );
                    damage.add_impact(grid, &Transform::IDENTITY, elsewhere, 4.0e9, &params);
                }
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
            assert!(!full.around);
            if !local.around {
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
