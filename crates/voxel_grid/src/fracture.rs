//! Which cells of a grid fail under stress and which groups of cells stay
//! connected afterwards.
//!
//! Connectivity is found over runs, not cells: every row of the grid is cut
//! into runs of consecutive cells along x, and runs that share an x in
//! neighbouring rows are joined. A solid grid has a run or two a row, so
//! grouping a grid of a million cells joins a few thousand runs instead of
//! flooding a million cells, and only the stressed box is searched for
//! failures.

use voxel_math::select_max;

use crate::damage::Damage;
use crate::grid::{Coord, Dims, Grid, VOXEL_SIZE_METERS};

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
    /// Every failed cell, in grid order.
    failed_cells: Vec<FailedCell>,
    /// The groups of cells that held.
    solid: Vec<Component>,
    /// The groups of cells that failed.
    failed: Vec<Component>,
    /// The solid group that stays in the source body.
    retained: Option<usize>,
    /// The mass of the failed cells in kilograms.
    failed_mass: f32,
}

impl Fracture {
    /// Finds the cells that fail under the stress and groups the rest.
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
        let mut failed_low = high;
        let mut failed_high = low;
        for z in low.z..=high.z {
            for y in low.y..=high.y {
                let row = grid.index_of(Coord { x: 0, y, z });
                for x in low.x..=high.x {
                    let index = row + x as usize;
                    let material = cells.get(index).copied().unwrap_or(0);
                    if material == 0 {
                        continue;
                    }
                    let strength = grid
                        .palette()
                        .get(usize::from(material))
                        .map_or(f32::INFINITY, |entry| entry.strength);
                    let stress = damage.stress().get(index).copied().unwrap_or(0.0);
                    if strength.is_finite() && stress >= strength {
                        let coord = Coord { x, y, z };
                        failed_low = lowest(failed_low, coord);
                        failed_high = highest(failed_high, coord);
                        failed_cells.push(FailedCell { coord, material });
                    }
                }
            }
        }
        if failed_cells.is_empty() {
            return None;
        }
        let mut remaining = cells.to_vec();
        let mut broken = vec![0u8; cells.len()];
        for cell in &failed_cells {
            let index = grid.index_of(cell.coord);
            remaining[index] = 0;
            broken[index] = 1;
        }
        let whole = Coord {
            x: dims.x.saturating_sub(1),
            y: dims.y.saturating_sub(1),
            z: dims.z.saturating_sub(1),
        };
        let solid = components(
            dims,
            &remaining,
            (Coord { x: 0, y: 0, z: 0 }, whole),
            Anchors {
                below: anchor_below,
                sides: anchor_sides,
            },
        );
        let failed = components(dims, &broken, (failed_low, failed_high), Anchors::NONE);
        let retained = retained_group(&solid, dynamic_source);
        let failed_mass = failed_mass(grid, &failed);
        let mut fracture = Self {
            failed_cells,
            solid,
            failed,
            retained,
            failed_mass,
        };
        fracture.cut_pieces(grid);
        Some(fracture)
    }

    /// Every failed cell, in grid order.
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

    /// The mass of the failed cells in kilograms.
    pub const fn failed_mass(&self) -> f32 {
        self.failed_mass
    }

    /// Clears every cell of the source that is not in the retained group.
    pub fn retain_in(&self, source: &mut Grid) {
        let Some(group) = self.retained.and_then(|index| self.solid.get(index)) else {
            return;
        };
        source.retain_runs(&group.runs);
    }

    /// Cuts every group except the retained one out of the source as a grid.
    fn cut_pieces(&mut self, source: &Grid) {
        let retained = self.retained;
        for (index, component) in self.solid.iter_mut().enumerate() {
            if retained != Some(index) {
                component.piece =
                    Some(source.extract(&component.runs, component.min, component.max));
            }
        }
        for component in &mut self.failed {
            component.piece = Some(source.extract(&component.runs, component.min, component.max));
        }
    }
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

/// The mass of every cell of the failed groups, from the source palette.
fn failed_mass(grid: &Grid, failed: &[Component]) -> f32 {
    let volume = VOXEL_SIZE_METERS.powf(3.0);
    let mut mass = 0.0;
    for component in failed {
        for run in &component.runs {
            for index in run.start..run.start + run.len {
                let material = grid.cells().get(index).copied().unwrap_or(0);
                let density = grid
                    .palette()
                    .get(usize::from(material))
                    .map_or(0.0, |entry| entry.density);
                mass += select_max(density, 0.001) * volume;
            }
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

/// Cuts the rows of a box of the grid into runs of the cells of `cells` that
/// are not zero, and returns them with where each row's runs start: one entry
/// a row of the box, layer by layer, and one more at the end.
fn cut_runs(dims: Dims, cells: &[u8], (low, high): (Coord, Coord)) -> (Vec<Link>, Vec<usize>) {
    let mut links: Vec<Link> = Vec::new();
    let mut rows = Vec::new();
    let width = dims.x as usize;
    for z in low.z..=high.z {
        for y in low.y..=high.y {
            rows.push(links.len());
            let start = (z as usize * dims.y as usize + y as usize) * width;
            let Some(row) = cells.get(start + low.x as usize..=start + high.x as usize) else {
                continue;
            };
            let mut x = 0;
            while let Some(skip) = row[x..].iter().position(|cell| *cell != 0) {
                let first = x + skip;
                let end = row[first..]
                    .iter()
                    .position(|cell| *cell == 0)
                    .map_or(row.len(), |length| first + length);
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
fn components(
    dims: Dims,
    cells: &[u8],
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
    use crate::damage::ImpactParams;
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
                    &cells,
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
        let chip = fracture.groups_mut(Group::Failed)[0].take_piece();
        assert_eq!(chip.as_ref().map(solid_cells), Some(1));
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
        assert_eq!(fracture.groups(Group::Failed).len(), 1);
        assert!(!fracture.groups(Group::Failed)[0].anchored());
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
            let found = components(dims, &cell(x, y, z), whole, sides);
            assert_eq!(found.len(), 1);
            assert!(found[0].anchored(), "{x} {y} {z}");
            let plain = components(dims, &cell(x, y, z), whole, Anchors::NONE);
            assert!(!plain[0].anchored(), "{x} {y} {z}");
        }
        for (x, y, z) in [(2, 0, 2), (2, 3, 2), (1, 1, 3)] {
            let found = components(dims, &cell(x, y, z), whole, sides);
            assert!(!found[0].anchored(), "{x} {y} {z}");
        }
    }
}
