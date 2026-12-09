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
const SPLAT_THREADS: u64 = 256;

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

/// The most voxels, solid or not, of a grid that is kept out of the volume
/// while it moves: a fragment, a prop or a body of a few metres. A larger grid
/// is written again every frame it moves in.
const SMALL_VOXELS: u64 = 32_768;

/// Frames a small grid must stay within a cell of where it was before it is
/// written into the volume.
const SETTLE_FRAMES: u8 = 3;

/// Small grids that are taken out of the volume or written into it in one
/// frame at most, under [`MAX_REGIONS`] so that their boxes are patched one
/// by one and never united into a box around a whole cloud of them. The
/// others wait their turn: one that left keeps its cells a few frames more,
/// and one that came to rest is traced through the cell index meanwhile.
const SMALL_BUDGET: u32 = 96;

/// Cells along a side of the bins the grids are sorted into, across the
/// ground, to find the grids that touch a region.
const BIN_CELLS: i32 = 32;

/// Bins a grid may touch and still be sorted into them; a grid that touches
/// more, a building or the ground, is tested against every region.
const WIDE_BINS: i32 = 16;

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
    /// The cells the volume holds it in; none while it casts nothing or is
    /// kept out of the volume.
    cells: CellBox,
    /// How many voxels it has, which is what splatting it costs.
    voxels: u64,
    /// Whether the volume holds the grid. A small grid in motion is kept out
    /// of it and traced through the cell index.
    held: bool,
    /// Whether the cells the volume holds the grid in are out of date, and
    /// wait for a frame with room to clear them.
    stale: bool,
    /// The box a grid kept out of the volume must stay in to come to rest.
    resting: CellBox,
    /// Frames it stayed in that box.
    still: u8,
}

/// The grids that touch a box of cells, found through bins across the ground
/// instead of a pass over every grid for every box.
struct Bins {
    /// Bins along X and Z.
    dims: [i32; 2],
    /// Where the grids of each bin start in `grids`, and one past the last.
    starts: Vec<u32>,
    /// The grids of every bin, a run for each.
    grids: Vec<u32>,
    /// The grids that touch too many bins to be sorted into them.
    wide: Vec<u32>,
}

impl Bins {
    /// The first and last bin a box touches along X and Z.
    fn span(&self, cells: &CellBox) -> [i32; 4] {
        let bin = |cell: i32, count: i32| cell.div_euclid(BIN_CELLS).clamp(0, count - 1);
        [
            bin(cells.min[0] - 1, self.dims[0]),
            bin(cells.max[0], self.dims[0]),
            bin(cells.min[2] - 1, self.dims[1]),
            bin(cells.max[2], self.dims[1]),
        ]
    }

    /// Sorts the grids the volume holds into bins.
    fn new(entries: &[Entry], volume: &Placement) -> Self {
        let along = |cells: u32| (cells.div_ceil(BIN_CELLS as u32) as i32).max(1);
        let mut bins = Self {
            dims: [along(volume.dims.x), along(volume.dims.z)],
            starts: Vec::new(),
            grids: Vec::new(),
            wide: Vec::new(),
        };
        let count = (bins.dims[0] * bins.dims[1]) as usize;
        let mut counts = vec![0_u32; count + 1];
        let spans: Vec<Option<[i32; 4]>> = entries
            .iter()
            .map(|entry| {
                (!entry.cells.is_empty())
                    .then(|| bins.span(&entry.cells))
                    .filter(|span| (span[1] - span[0] + 1) * (span[3] - span[2] + 1) <= WIDE_BINS)
            })
            .collect();
        for (index, (entry, span)) in entries.iter().zip(&spans).enumerate() {
            match span {
                Some(span) => {
                    for z in span[2]..=span[3] {
                        for x in span[0]..=span[1] {
                            counts[(z * bins.dims[0] + x) as usize] += 1;
                        }
                    }
                }
                None if !entry.cells.is_empty() => bins.wide.push(index as u32),
                None => {}
            }
        }
        let mut next = 0;
        for slot in &mut counts {
            let held = *slot;
            *slot = next;
            next += held;
        }
        bins.grids.resize(next as usize, 0);
        let mut cursor = counts.clone();
        for (index, span) in spans.iter().enumerate() {
            let Some(span) = span else {
                continue;
            };
            for z in span[2]..=span[3] {
                for x in span[0]..=span[1] {
                    let slot = &mut cursor[(z * bins.dims[0] + x) as usize];
                    bins.grids[*slot as usize] = index as u32;
                    *slot += 1;
                }
            }
        }
        bins.starts = counts;
        bins
    }

    /// Appends the grids whose cells touch `cells` to `found`, in rising
    /// order, each once.
    fn touching(&self, entries: &[Entry], cells: &CellBox, found: &mut Vec<u32>) {
        let first = found.len();
        let span = self.span(cells);
        found.extend_from_slice(&self.wide);
        for z in span[2]..=span[3] {
            for x in span[0]..=span[1] {
                let bin = (z * self.dims[0] + x) as usize;
                let run = self.starts[bin] as usize..self.starts[bin + 1] as usize;
                found.extend_from_slice(&self.grids[run]);
            }
        }
        found[first..].sort_unstable();
        let mut kept = first;
        for at in first..found.len() {
            let grid = found[at];
            let again = kept > first && found[kept - 1] == grid;
            if !again && entries[grid as usize].cells.touches(cells) {
                found[kept] = grid;
                kept += 1;
            }
        }
        found.truncate(kept);
    }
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

/// Whether a grid whose padded box is now `fresh` still lies within `cells`,
/// a padded box it had before: it moved or turned by less than the cell of
/// padding on every side.
fn stays_within(fresh: &CellBox, cells: &CellBox) -> bool {
    !fresh.is_empty()
        && (0..3).all(|axis| {
            fresh.min[axis] + BOX_MARGIN >= cells.min[axis]
                && fresh.max[axis] - BOX_MARGIN <= cells.max[axis]
        })
}

/// How far past a face of the volume a grid may reach and still be held
/// whole, in metres: a thousandth of a voxel, which no cell centre lies in.
/// A grid laid out to end on the face misses it by the rounding of its
/// origin, and would otherwise be traced through the cell index for nothing.
const FIT_SLACK_METERS: f32 = VOXEL_SIZE_METERS * 1e-3;

/// Whether the grid's world bounds lie inside the volume, give or take
/// [`FIT_SLACK_METERS`].
pub fn grid_fits(record: &GridRecord, volume: &Placement) -> bool {
    let (low, high) = world_bounds(record);
    let end = volume.origin
        + voxel_math::Vec3::new(
            volume.dims.x as f32,
            volume.dims.y as f32,
            volume.dims.z as f32,
        ) * VOXEL_SIZE_METERS;
    low.x >= volume.origin.x - FIT_SLACK_METERS
        && low.y >= volume.origin.y - FIT_SLACK_METERS
        && low.z >= volume.origin.z - FIT_SLACK_METERS
        && high.x <= end.x + FIT_SLACK_METERS
        && high.y <= end.y + FIT_SLACK_METERS
        && high.z <= end.z + FIT_SLACK_METERS
}

/// Unites boxes that overlap or touch while the box that holds two of them
/// has no more cells than the two together, so uniting never adds work: the
/// boxes a body left and entered become one, and boxes that only brush each
/// other stay apart. A looser rule compounds, each union taking in more
/// empty space than the last, until a cloud of debris is one box around all
/// of it; every box is filled by the same few dispatches however many there
/// are, so there is nothing to gain by having fewer.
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
                if both.cells() <= apart {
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
    ///
    /// A grid of at most [`SMALL_VOXELS`] voxels is treated otherwise, so
    /// that thousands of fragments in flight cost the volume nothing. It
    /// keeps the cells it was written with while it stays within a cell of
    /// them, however it shifts or turns there. Once it leaves them it is
    /// taken out of the volume, its cells cleared, and [`Tracker::holds`]
    /// says so, for the cell index to list it instead; it is written back
    /// when it has stayed within a cell of one place for [`SETTLE_FRAMES`]
    /// frames. A frame takes out and writes back [`SMALL_BUDGET`] grids at
    /// most.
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
        let mut budget = SMALL_BUDGET;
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
            let voxels: u64 = record.dims.iter().map(|&side| u64::from(side)).product();
            let entry = Entry {
                handle: key.handle,
                version: key.version,
                transform_version: key.transform_version,
                cells: CellBox::default(),
                voxels,
                held: true,
                stale: false,
                resting: CellBox::default(),
                still: 0,
            };
            if same_volume && voxels <= SMALL_VOXELS {
                let kept_place = old_place == Some(place);
                entries.push(small_entry(
                    entry,
                    old.map(|old| (old, kept_place)),
                    (record, volume),
                    (&mut budget, &mut dirty),
                ));
                continue;
            }
            let unchanged = old.filter(|old| {
                old_place == Some(place)
                    && old.held
                    && !old.stale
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
                    && old.held
                    && !old.stale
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
            entries.push(Entry { cells, ..entry });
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
        let update = if same_volume {
            self.patch(merge(reduce(dirty)), volume)
        } else {
            Update::Rebuild
        };
        if update == Update::Rebuild {
            for (entry, record) in self.entries.iter_mut().zip(records) {
                entry.cells = cast_cell_box(record, volume);
                entry.held = true;
                entry.stale = false;
            }
        }
        update
    }

    /// Whether the volume holds the grid at `place` of the table of the last
    /// update, as far as the grid lies inside it; a small grid in motion is
    /// not held, and neither is a grid past the table.
    pub fn holds(&self, place: usize) -> bool {
        self.entries.get(place).is_some_and(|entry| entry.held)
    }

    /// The update that fills `boxes` again, or a rebuild when that would cost
    /// more than building the volume anew.
    ///
    /// A region is filled one of two ways, whichever is cheaper for it. A
    /// gather tests every cell against every grid that touches the region,
    /// which costs the cells times those grids: right for the small box
    /// around a moving body. A splat clears the region and writes every voxel
    /// of those grids, which costs the cells and the voxels: right for a
    /// large region with hundreds of fragments in it. A grid is splatted once
    /// however many regions it touches, so once a region has chosen to splat
    /// a grid, the other regions that grid touches count it as paid for.
    fn patch(&self, boxes: Vec<CellBox>, volume: &Placement) -> Update {
        if boxes.is_empty() {
            return Update::Idle;
        }
        let splat_cost = |entry: &Entry| entry.voxels.max(SPLAT_THREADS) * SPLAT_WEIGHT;
        let total = u64::from(volume.dims.x) * u64::from(volume.dims.y) * u64::from(volume.dims.z);
        let every_voxel: u64 = self
            .entries
            .iter()
            .filter(|entry| !entry.cells.is_empty())
            .map(splat_cost)
            .sum();
        let rebuild_cost = total / CLEAR_DIVISOR + every_voxel;
        if boxes.len() > MAX_REGIONS {
            return Update::Rebuild;
        }
        let bins = Bins::new(&self.entries, volume);
        let mut candidates: Vec<u32> = Vec::new();
        let mut regions: Vec<Region> = boxes
            .into_iter()
            .map(|cells| {
                let candidate_offset = candidates.len() as u32;
                bins.touching(&self.entries, &cells, &mut candidates);
                let voxels: u64 = candidates[candidate_offset as usize..]
                    .iter()
                    .map(|&grid| splat_cost(&self.entries[grid as usize]))
                    .sum();
                let candidate_count = candidates.len() as u32 - candidate_offset;
                Region {
                    cells,
                    candidate_offset,
                    candidate_count,
                    splat: cells.cells() / CLEAR_DIVISOR + voxels
                        < gather_cost(&cells, candidate_count),
                }
            })
            .collect();
        let listed = |region: &Region| {
            let first = region.candidate_offset as usize;
            first..first + region.candidate_count as usize
        };
        let mut splatted = vec![false; self.entries.len()];
        for region in regions.iter().filter(|region| region.splat) {
            for &grid in &candidates[listed(region)] {
                splatted[grid as usize] = true;
            }
        }
        for region in regions.iter_mut().filter(|region| !region.splat) {
            let unpaid: u64 = candidates[listed(region)]
                .iter()
                .filter(|&&grid| !splatted[grid as usize])
                .map(|&grid| splat_cost(&self.entries[grid as usize]))
                .sum();
            if region.cells.cells() / CLEAR_DIVISOR + unpaid
                < gather_cost(&region.cells, region.candidate_count)
            {
                region.splat = true;
                for &grid in &candidates[listed(region)] {
                    splatted[grid as usize] = true;
                }
            }
        }
        let filled: u64 = regions
            .iter()
            .map(|region| {
                if region.splat {
                    region.cells.cells() / CLEAR_DIVISOR
                } else {
                    gather_cost(&region.cells, region.candidate_count)
                }
            })
            .sum();
        let written: u64 = self
            .entries
            .iter()
            .zip(&splatted)
            .filter(|(_, splatted)| **splatted)
            .map(|(entry, _)| splat_cost(entry))
            .sum();
        if (filled + written) * 4 > rebuild_cost * 3 {
            return Update::Rebuild;
        }
        Update::Patch {
            regions,
            candidates,
        }
    }
}

/// What gathering a box from `candidates` grids costs, in tests of a cell
/// against a grid.
fn gather_cost(cells: &CellBox, candidates: u32) -> u64 {
    cells.cells() * u64::from(candidates.max(1))
}

/// What the tracker remembers of a small grid after a frame, given what it
/// remembered before, `old`, with whether the grid kept its place in the
/// table, its record and the volume, and the grids the frame may still take
/// out or write back with the boxes it patches.
///
/// A grid the volume holds keeps its cells while it stays within them, and
/// is otherwise taken out, its cells patched; with no room left it keeps
/// them, marked stale, for a later frame. A grid kept out counts the frames
/// it stays in one place and is written back after [`SETTLE_FRAMES`] of
/// them. A grid that appears starts out of the volume, as a fragment that
/// has just broken off does well to.
fn small_entry(
    entry: Entry,
    old: Option<(Entry, bool)>,
    (record, volume): (&GridRecord, &Placement),
    (budget, dirty): (&mut u32, &mut Vec<CellBox>),
) -> Entry {
    let fresh = cast_cell_box(record, volume);
    let out = Entry {
        held: false,
        resting: fresh,
        ..entry
    };
    let Some((old, kept_place)) = old else {
        return out;
    };
    let moved = entry.transform_version != old.transform_version;
    if old.held {
        let keeps = kept_place
            && !old.stale
            && entry.version == old.version
            && record.casts() != old.cells.is_empty()
            && (!moved || stays_within(&fresh, &old.cells));
        if keeps {
            return Entry {
                cells: old.cells,
                ..entry
            };
        }
        if old.cells.is_empty() {
            return out;
        }
        if *budget == 0 {
            return Entry {
                cells: old.cells,
                stale: true,
                ..entry
            };
        }
        *budget -= 1;
        dirty.push(old.cells);
        return out;
    }
    let stays = !fresh.is_empty()
        && entry.version == old.version
        && (!moved || stays_within(&fresh, &old.resting));
    if !stays {
        return out;
    }
    let still = old.still.saturating_add(1);
    if still < SETTLE_FRAMES || *budget == 0 {
        return Entry {
            resting: old.resting,
            still,
            ..out
        };
    }
    *budget -= 1;
    dirty.push(fresh);
    Entry {
        cells: fresh,
        ..entry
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

    /// The key and record of grid `index`, forty voxels a side, at `x` metres.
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
                dims: [40; 3],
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

    /// The key and record of a grid of eight voxels a side at `x` metres,
    /// with a pose version.
    fn small_grid(index: u32, x: f32, transform_version: u64) -> (GridKey<'static>, GridRecord) {
        let (mut key, mut record) = grid(index, x);
        key.transform_version = transform_version;
        record.dims = [8; 3];
        (key, record)
    }

    /// Updates a tracker with a large grid and a small one at `x` metres.
    fn update_small(tracker: &mut Tracker, x: f32, transform_version: u64) -> Update {
        let (keys, records): (Vec<GridKey>, Vec<GridRecord>) =
            [grid(0, 2.0), small_grid(1, x, transform_version)]
                .into_iter()
                .unzip();
        tracker.update(&volume(), &keys, &records)
    }

    #[test]
    fn a_small_grid_leaves_the_volume_while_it_moves_and_returns_at_rest() {
        let mut tracker = Tracker::default();
        assert_eq!(update_small(&mut tracker, 12.0, 1), Update::Rebuild);
        assert!(tracker.holds(1));
        assert_eq!(update_small(&mut tracker, 12.04, 2), Update::Idle);
        assert!(tracker.holds(1));
        let left = update_small(&mut tracker, 13.0, 3);
        assert_eq!(patched(&left), Vec::<u32>::new());
        assert!(!tracker.holds(1));
        assert_eq!(update_small(&mut tracker, 14.0, 4), Update::Idle);
        for _ in 1..SETTLE_FRAMES {
            assert_eq!(update_small(&mut tracker, 14.0, 4), Update::Idle);
            assert!(!tracker.holds(1));
        }
        let back = update_small(&mut tracker, 14.0, 4);
        assert_eq!(patched(&back), vec![1]);
        assert!(tracker.holds(1));
        assert_eq!(update_small(&mut tracker, 14.0, 4), Update::Idle);
    }

    #[test]
    fn small_grids_leave_the_volume_a_budget_at_a_time() {
        let count = SMALL_BUDGET + 10;
        let layout = |shift: f32, version: u64| -> (Vec<GridKey>, Vec<GridRecord>) {
            (0..count)
                .map(|index| {
                    let (key, mut record) = small_grid(index, 1.0 + shift, version);
                    record.origin[2] = 0.2 * index as f32;
                    (key, record)
                })
                .unzip()
        };
        let mut tracker = Tracker::default();
        let (keys, records) = layout(0.0, 1);
        assert_eq!(tracker.update(&volume(), &keys, &records), Update::Rebuild);
        let (keys, records) = layout(5.0, 2);
        assert!(matches!(
            tracker.update(&volume(), &keys, &records),
            Update::Patch { .. }
        ));
        let held = (0..count as usize)
            .filter(|&place| tracker.holds(place))
            .count();
        assert_eq!(held, 10);
        tracker.update(&volume(), &keys, &records);
        assert!((0..count as usize).all(|place| !tracker.holds(place)));
    }
}
