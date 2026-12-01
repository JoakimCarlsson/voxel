//! Which parts of the world volume a frame must rebuild, found by comparing
//! the frame's grids with the previous frame's.

use std::collections::HashMap;

use voxel_math::select_clamp;

use crate::frame::{GridHandle, VOXEL_SIZE_METERS, VoxelBox, WorldVolume as Placement};
use crate::grid_table::{GridRecord, world_bounds};

/// Most dirty regions patched before the whole volume is rebuilt instead.
pub const MAX_REGIONS: usize = 128;

/// What writing a voxel of a grid into the volume costs, in tests of a cell
/// against a grid.
const SPLAT_WEIGHT: u64 = 2;

/// Threads that start for every grid a splat writes, however few voxels it
/// has, so the least a grid costs to splat, in voxels.
const SPLAT_THREADS: u64 = 64 * 256;

/// How many cells are cleared for the cost of one test of a cell against a
/// grid.
const CLEAR_DIVISOR: u64 = 2;

/// Cells along a side of the blocks dirty boxes are first united by when
/// there are too many.
const FIRST_BLOCK: i32 = 16;

/// Cells along a side of the largest blocks dirty boxes are united by.
const LAST_BLOCK: i32 = 4096;

/// Cells added around a grid's box on every side.
const BOX_MARGIN: i32 = 1;

/// A half open box of volume cells, from `min` inclusive to `max` exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellBox {
    /// The lowest cell of each axis.
    pub min: [i32; 3],
    /// One past the highest cell of each axis.
    pub max: [i32; 3],
}

impl CellBox {
    /// Whether the box holds no cell.
    pub fn is_empty(&self) -> bool {
        (0..3).any(|axis| self.min[axis] >= self.max[axis])
    }

    /// The number of cells in the box.
    pub fn cells(&self) -> u64 {
        if self.is_empty() {
            return 0;
        }
        (0..3)
            .map(|axis| (self.max[axis] - self.min[axis]) as u64)
            .product()
    }

    /// The cells along each axis.
    pub fn size(&self) -> [u32; 3] {
        [0, 1, 2].map(|axis| (self.max[axis] - self.min[axis]).max(0) as u32)
    }

    /// Whether the boxes overlap or touch on every axis.
    pub fn touches(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.max[axis] >= other.min[axis] && other.max[axis] >= self.min[axis])
    }

    /// The smallest box holding both.
    pub fn united(&self, other: &Self) -> Self {
        Self {
            min: [0, 1, 2].map(|axis| self.min[axis].min(other.min[axis])),
            max: [0, 1, 2].map(|axis| self.max[axis].max(other.max[axis])),
        }
    }

    /// The box of the next coarser level, rounding the minimum down and the
    /// maximum up.
    pub fn coarser(&self) -> Self {
        Self {
            min: self.min.map(|value| value.div_euclid(2)),
            max: self.max.map(|value| (value + 1).div_euclid(2)),
        }
    }
}

/// What the tracker remembers of a grid between frames.
#[derive(Clone, Copy, Debug)]
struct Entry {
    /// The grid.
    handle: GridHandle,
    /// Its content version.
    version: u64,
    /// Its pose version.
    transform_version: u64,
    /// The cells it covered; none while it casts nothing.
    cells: CellBox,
    /// How many voxels it has, which is what splatting it costs.
    voxels: u64,
}

/// The identity and versions of a grid, as the tracker compares them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridKey<'a> {
    /// The grid.
    pub handle: GridHandle,
    /// Its content version.
    pub version: u64,
    /// Its pose version.
    pub transform_version: u64,
    /// Boxes that hold every voxel written since `changed_since`, when the
    /// grid's owner knows them: an edit then dirties the cells of those
    /// boxes instead of every cell the grid covers.
    pub changed: &'a [VoxelBox],
    /// The content version `changed` starts from.
    pub changed_since: u64,
}

/// A dirty box with the grids that may fill it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The cells to fill again.
    pub cells: CellBox,
    /// Where the region's candidates start in the candidate list.
    pub candidate_offset: u32,
    /// How many candidates the region has.
    pub candidate_count: u32,
    /// Whether the region is cleared and its candidates splatted into it,
    /// rather than each of its cells gathered from them.
    pub splat: bool,
}

/// What the volume needs this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// Nothing changed.
    Idle,
    /// Clear and splat every grid.
    Rebuild,
    /// Gather the dirty regions again.
    Patch {
        /// The dirty regions.
        regions: Vec<Region>,
        /// Grid table indices, a run for each region.
        candidates: Vec<u32>,
    },
}

/// The cells of the volume a grid covers, padded by a cell and clamped.
pub fn grid_cell_box(record: &GridRecord, volume: &Placement) -> CellBox {
    let (low, high) = world_bounds(record);
    let voxel = VOXEL_SIZE_METERS;
    let lows = [
        (low.x - volume.origin.x) / voxel,
        (low.y - volume.origin.y) / voxel,
        (low.z - volume.origin.z) / voxel,
    ];
    let highs = [
        (high.x - volume.origin.x) / voxel,
        (high.y - volume.origin.y) / voxel,
        (high.z - volume.origin.z) / voxel,
    ];
    let dims = [volume.dims.x, volume.dims.y, volume.dims.z];
    let mut cells = CellBox::default();
    for axis in 0..3 {
        let limit = dims[axis] as f32;
        let first = select_clamp(lows[axis].floor() - BOX_MARGIN as f32, 0.0, limit);
        let last = select_clamp(highs[axis].ceil() + BOX_MARGIN as f32, 0.0, limit);
        cells.min[axis] = first as i32;
        cells.max[axis] = last as i32;
    }
    cells
}

/// The cells of the volume a box of a grid's voxels covers, padded by a cell
/// and clamped: the part of the grid an edit of those voxels can change.
fn voxel_cell_box(record: &GridRecord, voxels: &VoxelBox, volume: &Placement) -> CellBox {
    let low = [0, 1, 2].map(|axis| voxels.min[axis].min(record.dims[axis]));
    let high = [0, 1, 2].map(|axis| (voxels.max[axis] + 1).min(record.dims[axis]));
    let step = |basis: [f32; 3], count: u32| {
        voxel_math::Vec3::from_array(basis) * (count as f32 * VOXEL_SIZE_METERS)
    };
    let origin = voxel_math::Vec3::from_array(record.origin)
        + step(record.basis_x, low[0])
        + step(record.basis_y, low[1])
        + step(record.basis_z, low[2]);
    let part = GridRecord {
        origin: origin.to_array(),
        dims: [0, 1, 2].map(|axis| high[axis].saturating_sub(low[axis])),
        ..*record
    };
    grid_cell_box(&part, volume)
}

/// The cells of the volume a grid fills: its box, or none while its fade
/// keeps it out of secondary rays.
fn cast_cell_box(record: &GridRecord, volume: &Placement) -> CellBox {
    if record.casts() {
        grid_cell_box(record, volume)
    } else {
        CellBox::default()
    }
}

/// Whether the grid's world bounds lie entirely inside the volume.
pub fn grid_fits(record: &GridRecord, volume: &Placement) -> bool {
    let (low, high) = world_bounds(record);
    let end = volume.origin
        + voxel_math::Vec3::new(
            volume.dims.x as f32,
            volume.dims.y as f32,
            volume.dims.z as f32,
        ) * VOXEL_SIZE_METERS;
    low.x >= volume.origin.x
        && low.y >= volume.origin.y
        && low.z >= volume.origin.z
        && high.x <= end.x
        && high.y <= end.y
        && high.z <= end.z
}

/// Unites boxes that overlap or touch while the box that holds two of them
/// has few cells that neither held: at most half as many again as the two
/// together. Boxes that only brush each other across a wide gap are left
/// apart, so a cloud of debris does not chain into one box around all of it.
fn merge(mut boxes: Vec<CellBox>) -> Vec<CellBox> {
    boxes.retain(|cells| !cells.is_empty());
    let mut merged = true;
    while merged {
        merged = false;
        'search: for first in 0..boxes.len() {
            for second in first + 1..boxes.len() {
                if !boxes[first].touches(&boxes[second]) {
                    continue;
                }
                let both = boxes[first].united(&boxes[second]);
                let apart = boxes[first].cells() + boxes[second].cells();
                if both.cells() * 2 <= apart * 3 {
                    boxes[first] = both;
                    boxes.remove(second);
                    merged = true;
                    break 'search;
                }
            }
        }
    }
    boxes
}

/// Unites boxes until at most [`MAX_REGIONS`] are left, by the block of the
/// volume their lowest corner lies in: blocks of [`FIRST_BLOCK`] cells first,
/// then of twice that, and so on. Boxes far apart stay apart, and the time
/// grows with the number of boxes and not with its square, so a frame in
/// which thousands of fragments fly costs the cells around them and not a
/// rebuild of the whole volume.
fn reduce(mut boxes: Vec<CellBox>) -> Vec<CellBox> {
    boxes.retain(|cells| !cells.is_empty());
    let mut block = FIRST_BLOCK;
    while boxes.len() > MAX_REGIONS && block < LAST_BLOCK {
        let mut blocks: HashMap<[i32; 3], CellBox> = HashMap::new();
        for cells in boxes {
            blocks
                .entry(cells.min.map(|cell| cell.div_euclid(block)))
                .and_modify(|held| *held = held.united(&cells))
                .or_insert(cells);
        }
        let mut united: Vec<([i32; 3], CellBox)> = blocks.into_iter().collect();
        united.sort_unstable_by_key(|(key, _)| *key);
        boxes = united.into_iter().map(|(_, cells)| cells).collect();
        block *= 2;
    }
    boxes
}

/// Remembers each grid between frames to find what part of the volume changed.
#[derive(Default)]
pub struct Tracker {
    /// The grids of the last frame, in table order.
    entries: Vec<Entry>,
    /// The list the next frame's grids are written to, kept for its room.
    spare: Vec<Entry>,
    /// The volume of the last frame, once there was one.
    volume: Option<Placement>,
}

impl Tracker {
    /// Forgets everything, so the next update rebuilds.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Compares a frame's grids with the last frame's. `grids` names each grid
    /// with its versions, beside its record, in table order.
    ///
    /// Grids are matched by handle. The volume stores each cell's grid by its
    /// place in the table, so the cells of a grid are dirty when it appeared,
    /// disappeared, changed, moved, took another place in the table or
    /// started or stopped casting as its fade crossed the threshold, and
    /// every other grid's cells stay as they are. A grid that does not cast
    /// covers no cells and is no region's candidate.
    ///
    /// A grid is looked for at the place it had in the last frame first, so a
    /// frame whose grids kept their places compares them in one pass; the
    /// grids of the last frame are indexed by handle only once a grid is
    /// found to have moved in the table. A grid that kept its place, its
    /// versions and its casting keeps the cells worked out for it before.
    pub fn update(
        &mut self,
        volume: &Placement,
        grids: &[GridKey<'_>],
        records: &[GridRecord],
    ) -> Update {
        let same_volume = self.volume.as_ref() == Some(volume);
        let before = std::mem::take(&mut self.entries);
        let mut entries = std::mem::take(&mut self.spare);
        entries.clear();
        let mut dirty = Vec::new();
        let mut matched = vec![false; if same_volume { before.len() } else { 0 }];
        let mut places: Option<HashMap<GridHandle, usize>> = None;
        for (place, (key, record)) in grids.iter().zip(records).enumerate() {
            let old_place = if !same_volume {
                None
            } else if before
                .get(place)
                .is_some_and(|old| old.handle == key.handle)
            {
                Some(place)
            } else {
                places
                    .get_or_insert_with(|| {
                        before
                            .iter()
                            .enumerate()
                            .map(|(place, entry)| (entry.handle, place))
                            .collect()
                    })
                    .get(&key.handle)
                    .copied()
                    .filter(|&old_place| !matched[old_place])
            };
            let old = old_place.map(|old_place| {
                matched[old_place] = true;
                before[old_place]
            });
            let unchanged = old.filter(|old| {
                old_place == Some(place)
                    && key.version == old.version
                    && key.transform_version == old.transform_version
                    && record.casts() != old.cells.is_empty()
            });
            let cells = match unchanged {
                Some(old) => old.cells,
                None => cast_cell_box(record, volume),
            };
            let edited = old.filter(|old| {
                unchanged.is_none()
                    && old_place == Some(place)
                    && key.transform_version == old.transform_version
                    && !key.changed.is_empty()
                    && key.changed_since == old.version
                    && record.casts()
                    && !old.cells.is_empty()
            });
            if same_volume && edited.is_some() {
                dirty.extend(
                    key.changed
                        .iter()
                        .map(|voxels| voxel_cell_box(record, voxels, volume)),
                );
            } else if same_volume && unchanged.is_none() {
                if let Some(old) = old {
                    dirty.push(old.cells);
                }
                dirty.push(cells);
            }
            entries.push(Entry {
                handle: key.handle,
                version: key.version,
                transform_version: key.transform_version,
                cells,
                voxels: record.dims.iter().map(|&side| u64::from(side)).product(),
            });
        }
        dirty.extend(
            before
                .iter()
                .zip(&matched)
                .filter(|(_, matched)| !**matched)
                .map(|(entry, _)| entry.cells),
        );
        dirty.retain(|cells| !cells.is_empty());
        self.entries = entries;
        self.spare = before;
        self.volume = Some(*volume);
        if !same_volume {
            return Update::Rebuild;
        }
        self.patch(merge(reduce(dirty)), volume)
    }

    /// The update that fills `boxes` again, or a rebuild when that would cost
    /// more than building the volume anew.
    ///
    /// A region is filled one of two ways, whichever is cheaper for it. A
    /// gather tests every cell against every grid that touches the region,
    /// which costs the cells times those grids: right for the small box
    /// around a moving body. A splat clears the region and writes every voxel
    /// of those grids, which costs the cells and the voxels: right for a
    /// large region with hundreds of fragments in it.
    fn patch(&self, boxes: Vec<CellBox>, volume: &Placement) -> Update {
        if boxes.is_empty() {
            return Update::Idle;
        }
        let total = u64::from(volume.dims.x) * u64::from(volume.dims.y) * u64::from(volume.dims.z);
        let every_voxel: u64 = self
            .entries
            .iter()
            .filter(|entry| !entry.cells.is_empty())
            .map(|entry| entry.voxels.max(SPLAT_THREADS))
            .sum();
        let rebuild_cost = total / CLEAR_DIVISOR + every_voxel * SPLAT_WEIGHT;
        if boxes.len() > MAX_REGIONS {
            return Update::Rebuild;
        }
        let mut candidates = Vec::new();
        let mut cost = 0_u64;
        let regions = boxes
            .into_iter()
            .map(|cells| {
                let candidate_offset = candidates.len() as u32;
                let mut voxels = 0_u64;
                for (index, entry) in self.entries.iter().enumerate() {
                    if !entry.cells.is_empty() && entry.cells.touches(&cells) {
                        candidates.push(index as u32);
                        voxels += entry.voxels.max(SPLAT_THREADS);
                    }
                }
                let candidate_count = candidates.len() as u32 - candidate_offset;
                let gather = cells.cells() * u64::from(candidate_count.max(1));
                let splat = cells.cells() / CLEAR_DIVISOR + voxels * SPLAT_WEIGHT;
                cost += gather.min(splat);
                Region {
                    cells,
                    candidate_offset,
                    candidate_count,
                    splat: splat < gather,
                }
            })
            .collect::<Vec<Region>>();
        if cost * 4 > rebuild_cost * 3 {
            return Update::Rebuild;
        }
        Update::Patch {
            regions,
            candidates,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::WorldVolumeDims;
    use voxel_math::Vec3;

    /// A volume of 256 cells a side at the origin.
    fn volume() -> Placement {
        Placement {
            enabled: true,
            origin: Vec3::ZERO,
            dims: WorldVolumeDims {
                x: 256,
                y: 256,
                z: 256,
            },
        }
    }

    /// The key and record of grid `index`, eight voxels a side, at `x` metres.
    fn grid(index: u32, x: f32) -> (GridKey<'static>, GridRecord) {
        (
            GridKey {
                handle: GridHandle {
                    index,
                    generation: 1,
                },
                version: 1,
                transform_version: 1,
                changed: &[],
                changed_since: 0,
            },
            GridRecord {
                origin: [x, 2.0, 2.0],
                voxel_word_offset: 0,
                dims: [8; 3],
                palette_offset: 0,
                basis_x: [1.0, 0.0, 0.0],
                inverse_x: 1.0,
                basis_y: [0.0, 1.0, 0.0],
                inverse_y: 1.0,
                basis_z: [0.0, 0.0, 1.0],
                inverse_z: 1.0,
                dissolve: 0,
                padding: [0; 3],
            },
        )
    }

    /// Updates a tracker with grids given as index and position.
    fn update(tracker: &mut Tracker, grids: &[(u32, f32)]) -> Update {
        let (keys, records): (Vec<GridKey>, Vec<GridRecord>) =
            grids.iter().map(|&(index, x)| grid(index, x)).unzip();
        tracker.update(&volume(), &keys, &records)
    }

    /// The candidates of the only region of a patch.
    fn patched(update: &Update) -> Vec<u32> {
        match update {
            Update::Patch {
                regions,
                candidates,
            } if regions.len() == 1 => candidates.clone(),
            other => panic!("expected one patched region, got {other:?}"),
        }
    }

    #[test]
    fn an_added_grid_patches_only_its_cells() {
        let mut tracker = Tracker::default();
        assert_eq!(
            update(&mut tracker, &[(0, 2.0), (1, 10.0)]),
            Update::Rebuild
        );
        assert_eq!(update(&mut tracker, &[(0, 2.0), (1, 10.0)]), Update::Idle);
        let added = update(&mut tracker, &[(0, 2.0), (1, 10.0), (2, 20.0)]);
        assert_eq!(patched(&added), vec![2]);
    }

    #[test]
    fn a_removed_grid_patches_its_cells_and_those_of_the_grid_that_took_its_place() {
        let mut tracker = Tracker::default();
        update(&mut tracker, &[(0, 2.0), (1, 10.0), (2, 20.0)]);
        let removed = update(&mut tracker, &[(2, 20.0), (1, 10.0)]);
        let Update::Patch { regions, .. } = &removed else {
            panic!("expected a patch, got {removed:?}");
        };
        assert_eq!(regions.len(), 2);
        assert!(regions.iter().all(|region| region.candidate_count <= 1));
    }

    #[test]
    fn grids_outside_the_volume_change_nothing() {
        let mut tracker = Tracker::default();
        update(&mut tracker, &[(0, 2.0)]);
        assert_eq!(update(&mut tracker, &[(0, 2.0), (1, 900.0)]), Update::Idle);
        assert_eq!(update(&mut tracker, &[(0, 2.0)]), Update::Idle);
    }

    #[test]
    fn a_grid_that_stops_casting_patches_its_cells_without_being_a_candidate() {
        let mut tracker = Tracker::default();
        let (keys, mut records): (Vec<GridKey>, Vec<GridRecord>) =
            [grid(0, 2.0), grid(1, 2.4)].into_iter().unzip();
        tracker.update(&volume(), &keys, &records);
        records[1].dissolve = crate::grid_table::DISSOLVE_NO_CAST | 200;
        let faded = tracker.update(&volume(), &keys, &records);
        assert_eq!(patched(&faded), vec![0]);
        assert_eq!(tracker.update(&volume(), &keys, &records), Update::Idle);
        records[1].dissolve = 0;
        let back = tracker.update(&volume(), &keys, &records);
        assert_eq!(patched(&back), vec![0, 1]);
    }
}
