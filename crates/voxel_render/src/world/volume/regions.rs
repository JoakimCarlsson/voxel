//! Which parts of the world volume a frame must rebuild, found by comparing
//! the frame's grids with the previous frame's.

use voxel_math::select_clamp;

use crate::frame::{GridHandle, VOXEL_SIZE_METERS, WorldVolume as Placement};
use crate::grid_table::{GridRecord, world_bounds};

/// Most dirty regions patched before the whole volume is rebuilt instead.
const MAX_REGIONS: usize = 16;

/// The share of the volume, as a divisor, that dirty regions may cover before
/// the whole volume is rebuilt.
const MAX_REGION_FRACTION: u64 = 8;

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
    /// The cells it covered.
    cells: CellBox,
}

/// The identity and versions of a grid, as the tracker compares them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridKey {
    /// The grid.
    pub handle: GridHandle,
    /// Its content version.
    pub version: u64,
    /// Its pose version.
    pub transform_version: u64,
}

/// A dirty box with the grids that may fill it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The cells to gather again.
    pub cells: CellBox,
    /// Where the region's candidates start in the candidate list.
    pub candidate_offset: u32,
    /// How many candidates the region has.
    pub candidate_count: u32,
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

/// Drops empty boxes and unites boxes that overlap or touch until none do.
fn merge(mut boxes: Vec<CellBox>) -> Vec<CellBox> {
    boxes.retain(|cells| !cells.is_empty());
    let mut merged = true;
    while merged {
        merged = false;
        'search: for first in 0..boxes.len() {
            for second in first + 1..boxes.len() {
                if boxes[first].touches(&boxes[second]) {
                    boxes[first] = boxes[first].united(&boxes[second]);
                    boxes.remove(second);
                    merged = true;
                    break 'search;
                }
            }
        }
    }
    boxes
}

/// Remembers each grid between frames to find what part of the volume changed.
#[derive(Default)]
pub struct Tracker {
    /// The grids of the last frame, in table order.
    entries: Vec<Entry>,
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
    pub fn update(
        &mut self,
        volume: &Placement,
        grids: &[GridKey],
        records: &[GridRecord],
    ) -> Update {
        let entries: Vec<Entry> = grids
            .iter()
            .zip(records)
            .map(|(key, record)| Entry {
                handle: key.handle,
                version: key.version,
                transform_version: key.transform_version,
                cells: grid_cell_box(record, volume),
            })
            .collect();
        let same_order = self.volume.as_ref() == Some(volume)
            && entries.len() == self.entries.len()
            && entries
                .iter()
                .zip(&self.entries)
                .all(|(now, before)| now.handle == before.handle);
        let mut dirty = Vec::new();
        if same_order {
            for (now, before) in entries.iter().zip(&self.entries) {
                if now.version != before.version
                    || now.transform_version != before.transform_version
                {
                    dirty.push(before.cells);
                    dirty.push(now.cells);
                }
            }
        }
        let first_frame = self.volume.is_none();
        self.entries = entries;
        self.volume = Some(*volume);
        if first_frame || !same_order {
            return Update::Rebuild;
        }
        self.patch(merge(dirty), volume)
    }

    /// The update that gathers `boxes` again, or a rebuild when they are too many or too large.
    fn patch(&self, boxes: Vec<CellBox>, volume: &Placement) -> Update {
        let total = u64::from(volume.dims.x) * u64::from(volume.dims.y) * u64::from(volume.dims.z);
        let dirty: u64 = boxes.iter().map(CellBox::cells).sum();
        if boxes.len() > MAX_REGIONS || dirty * MAX_REGION_FRACTION > total {
            return Update::Rebuild;
        }
        if boxes.is_empty() {
            return Update::Idle;
        }
        let mut candidates = Vec::new();
        let regions = boxes
            .into_iter()
            .map(|cells| {
                let candidate_offset = candidates.len() as u32;
                candidates.extend(
                    self.entries
                        .iter()
                        .enumerate()
                        .filter(|(_, entry)| entry.cells.touches(&cells))
                        .map(|(index, _)| index as u32),
                );
                Region {
                    cells,
                    candidate_offset,
                    candidate_count: candidates.len() as u32 - candidate_offset,
                }
            })
            .collect();
        Update::Patch {
            regions,
            candidates,
        }
    }
}
