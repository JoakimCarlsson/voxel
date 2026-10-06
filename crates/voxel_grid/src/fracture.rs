//! Which cells of a grid fail under stress and which groups of cells stay
//! connected afterwards.

use std::collections::VecDeque;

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

/// A face-connected group of cells, cut out of the source grid as its own
/// grid.
#[derive(Debug)]
pub struct Component {
    /// The linear indices of the cells in the source grid, in search order.
    cells: Vec<usize>,
    /// The smallest coordinates of the group.
    min: Coord,
    /// The largest coordinates of the group.
    max: Coord,
    /// Whether a cell of the group is at or below the anchor layer.
    anchored: bool,
    /// The group as a grid, until the caller takes it.
    piece: Option<Grid>,
}

impl Component {
    /// The number of cells.
    pub const fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether the group has no cells.
    pub const fn is_empty(&self) -> bool {
        self.cells.is_empty()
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
    /// negative anchors none. A dynamic source keeps its largest group; any
    /// other keeps its largest anchored one. `None` when nothing fails.
    pub fn analyze(
        grid: &Grid,
        damage: &Damage,
        anchor_below: i32,
        dynamic_source: bool,
    ) -> Option<Self> {
        let cells = grid.cells();
        let mut failed = vec![false; cells.len()];
        let mut remaining = vec![false; cells.len()];
        let mut failed_cells = Vec::new();
        for (index, (&material, &stress)) in cells.iter().zip(damage.stress()).enumerate() {
            if material == 0 {
                continue;
            }
            let strength = grid
                .palette()
                .get(usize::from(material))
                .map_or(f32::INFINITY, |entry| entry.strength);
            let breaks = strength.is_finite() && stress >= strength;
            if let (Some(flag), Some(kept)) = (failed.get_mut(index), remaining.get_mut(index)) {
                *flag = breaks;
                *kept = !breaks;
            }
            if breaks {
                failed_cells.push(FailedCell {
                    coord: grid.coord_of(index),
                    material,
                });
            }
        }
        if failed_cells.is_empty() {
            return None;
        }
        let solid = components(grid, &remaining, anchor_below);
        let failed = components(grid, &failed, -1);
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
        let mut keep = vec![false; source.cells().len()];
        for &index in &group.cells {
            if let Some(flag) = keep.get_mut(index) {
                *flag = true;
            }
        }
        source.retain_cells(|index| keep.get(index).copied().unwrap_or(false));
    }

    /// Cuts every group except the retained one out of the source as a grid.
    fn cut_pieces(&mut self, source: &Grid) {
        let retained = self.retained;
        for (index, component) in self.solid.iter_mut().enumerate() {
            if retained != Some(index) {
                component.piece =
                    Some(source.extract(&component.cells, component.min, component.max));
            }
        }
        for component in &mut self.failed {
            component.piece = Some(source.extract(&component.cells, component.min, component.max));
        }
    }
}

/// The solid group that stays: the largest eligible one, else the largest.
fn retained_group(solid: &[Component], dynamic_source: bool) -> Option<usize> {
    let mut retained: Option<usize> = None;
    for (index, component) in solid.iter().enumerate() {
        let eligible = dynamic_source || component.anchored;
        let larger = retained.is_none_or(|best| {
            solid
                .get(best)
                .is_some_and(|current| component.cells.len() > current.cells.len())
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
                    .is_some_and(|current| component.cells.len() > current.cells.len())
            });
            if larger {
                largest = Some(index);
            }
        }
        largest
    })
}

/// The mass of the cells of the failed groups, summed group by group in search
/// order.
fn failed_mass(grid: &Grid, failed: &[Component]) -> f32 {
    let volume = VOXEL_SIZE_METERS.powf(3.0);
    let mut mass = 0.0;
    for component in failed {
        for &index in &component.cells {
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

/// The offsets to the six face neighbours.
const FACE_OFFSETS: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

/// The coordinate a face offset leads to, when it stays inside the grid.
fn neighbour(dims: Dims, coord: Coord, offset: [i32; 3]) -> Option<Coord> {
    let step = |value: u32, delta: i32, extent: u32| {
        let moved = i64::from(value) + i64::from(delta);
        u32::try_from(moved).ok().filter(|&moved| moved < extent)
    };
    Some(Coord {
        x: step(coord.x, offset[0], dims.x)?,
        y: step(coord.y, offset[1], dims.y)?,
        z: step(coord.z, offset[2], dims.z)?,
    })
}

/// Finds the face-connected groups of selected cells with a breadth-first
/// search, in order of their first cell.
fn components(grid: &Grid, selected: &[bool], anchor_below: i32) -> Vec<Component> {
    let dims = grid.dims();
    let mut visited = vec![false; selected.len()];
    let mut result = Vec::new();
    for start in 0..selected.len() {
        let wanted = selected.get(start).copied().unwrap_or(false);
        if !wanted || visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let first = grid.coord_of(start);
        let mut component = Component {
            cells: Vec::new(),
            min: first,
            max: first,
            anchored: false,
            piece: None,
        };
        let mut pending = VecDeque::from([start]);
        if let Some(flag) = visited.get_mut(start) {
            *flag = true;
        }
        while let Some(current) = pending.pop_front() {
            component.cells.push(current);
            let coord = grid.coord_of(current);
            component.min = Coord {
                x: component.min.x.min(coord.x),
                y: component.min.y.min(coord.y),
                z: component.min.z.min(coord.z),
            };
            component.max = Coord {
                x: component.max.x.max(coord.x),
                y: component.max.y.max(coord.y),
                z: component.max.z.max(coord.z),
            };
            component.anchored =
                component.anchored || i64::from(coord.y) <= i64::from(anchor_below);
            for offset in FACE_OFFSETS {
                let Some(next) = neighbour(dims, coord, offset) else {
                    continue;
                };
                let index = grid.index_of(next);
                let chosen = selected.get(index).copied().unwrap_or(false);
                if let Some(flag) = visited.get_mut(index)
                    && chosen
                    && !*flag
                {
                    *flag = true;
                    pending.push_back(index);
                }
            }
        }
        result.push(component);
    }
    result
}
