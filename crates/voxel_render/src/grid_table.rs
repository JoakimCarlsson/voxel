//! The grid table: where each grid's voxels and palette live in the shared
//! buffers, its pose, and the occupancy hierarchy that lets rays skip empty
//! space.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher};

use voxel_math::{Vec3, select_clamp, select_max};

use crate::frame::{
    Grid, GridDims, GridFade, GridHandle, Material, PALETTE_SIZE, VOXEL_SIZE_METERS, VoxelBox,
};

/// Voxels per side of an occupancy brick, as a shift.
const BRICK_SHIFT: u32 = 2;

/// Voxels per side of an occupancy block, as a shift.
const BLOCK_SHIFT: u32 = 4;

/// Steps of the dither a fading grid is drawn through.
pub const FADE_LEVELS: u32 = 256;

/// The bits of [`GridRecord::dissolve`] that count the dither levels a grid
/// is missing from.
pub const DISSOLVE_LEVEL_MASK: u32 = 0x1ff;

/// The bit of [`GridRecord::dissolve`] set when the grid takes the
/// complementary pixels of the dither.
pub const DISSOLVE_COMPLEMENT: u32 = 1 << 16;

/// The bit of [`GridRecord::dissolve`] set when secondary rays and the world
/// volume leave the grid out.
pub const DISSOLVE_NO_CAST: u32 = 1 << 17;

/// A grid's place in the buffers, its pose and its fade.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GridRecord {
    /// World position of the grid's corner.
    pub origin: [f32; 3],
    /// Word offset of the grid's voxels in the voxel buffer.
    pub voxel_word_offset: u32,
    /// Extent in voxels.
    pub dims: [u32; 3],
    /// Index of the grid's first palette entry.
    pub palette_offset: u32,
    /// Grid X axis in world space.
    pub basis_x: [f32; 3],
    /// One over the squared length of the X axis.
    pub inverse_x: f32,
    /// Grid Y axis in world space.
    pub basis_y: [f32; 3],
    /// One over the squared length of the Y axis.
    pub inverse_y: f32,
    /// Grid Z axis in world space.
    pub basis_z: [f32; 3],
    /// One over the squared length of the Z axis.
    pub inverse_z: f32,
    /// The grid's fade as the shaders read it: the dither levels of
    /// [`FADE_LEVELS`] the grid is missing from in the bits of
    /// [`DISSOLVE_LEVEL_MASK`], then [`DISSOLVE_COMPLEMENT`] and
    /// [`DISSOLVE_NO_CAST`]. Zero is a grid that is fully there.
    pub dissolve: u32,
    /// Padding to the 96 bytes of the WGSL struct.
    pub padding: [u32; 3],
}

const _: () = assert!(std::mem::size_of::<GridRecord>() == 96);

impl GridRecord {
    /// Whether the primary pass draws any pixel of the grid.
    pub const fn is_drawn(&self) -> bool {
        self.dissolve & DISSOLVE_LEVEL_MASK < FADE_LEVELS
    }

    /// Whether secondary rays and the world volume count the grid as there.
    pub const fn casts(&self) -> bool {
        self.dissolve & DISSOLVE_NO_CAST == 0
    }
}

/// Packs a fade for [`GridRecord::dissolve`]. The levels the grid is drawn on
/// are rounded up, so two grids whose amounts add up to one, one of them
/// complementary, never leave a dither level to neither of them.
pub fn dissolve_of(fade: GridFade) -> u32 {
    let levels = (fade.amount() * FADE_LEVELS as f32).ceil() as u32;
    let missing = FADE_LEVELS - levels.min(FADE_LEVELS);
    let complement = if fade.complement() && missing != 0 {
        DISSOLVE_COMPLEMENT
    } else {
        0
    };
    let no_cast = if fade.casts() { 0 } else { DISSOLVE_NO_CAST };
    missing | complement | no_cast
}

/// One palette material as the shaders read it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PaletteEntry {
    /// Linear albedo.
    pub color: [f32; 3],
    /// Emissive intensity.
    pub emissive: f32,
    /// Surface roughness.
    pub roughness: f32,
    /// Metallic factor.
    pub metallic: f32,
    /// Transmission factor.
    pub transmission: f32,
    /// Padding to 32 bytes.
    pub padding: f32,
}

impl PaletteEntry {
    /// The entry of an unwritten palette slot: white, fully rough.
    pub const fn default_entry() -> Self {
        Self {
            color: [1.0; 3],
            emissive: 0.0,
            roughness: 1.0,
            metallic: 0.0,
            transmission: 0.0,
            padding: 0.0,
        }
    }

    /// Converts a material, clamping emissive, roughness, metallic and
    /// transmission to valid ranges.
    pub fn of(material: &Material) -> Self {
        Self {
            color: [material.color.r, material.color.g, material.color.b],
            emissive: select_max(material.emissive, 0.0),
            roughness: select_clamp(material.roughness, 0.02, 1.0),
            metallic: select_clamp(material.metallic, 0.0, 1.0),
            transmission: select_clamp(material.transmission, 0.0, 1.0),
            padding: 0.0,
        }
    }
}

/// Cells of side `1 << shift` needed to cover `voxels`.
fn cells_along(voxels: u32, shift: u32) -> u32 {
    (voxels + (1 << shift) - 1) >> shift
}

/// Words needed to hold `bits`.
fn bit_words(bits: u64) -> u32 {
    bits.div_ceil(32) as u32
}

/// Cells of side `1 << shift` in a grid of `dims`.
fn level_bits(dims: GridDims, shift: u32) -> u64 {
    u64::from(cells_along(dims.x, shift))
        * u64::from(cells_along(dims.y, shift))
        * u64::from(cells_along(dims.z, shift))
}

/// Words the voxels of a grid take, four to a word.
pub fn voxel_words(grid: &Grid<'_>) -> u32 {
    grid.materials.len().div_ceil(4) as u32
}

/// Words of the two occupancy levels of a grid of `dims`.
pub fn occupancy_words(dims: GridDims) -> u32 {
    bit_words(level_bits(dims, BRICK_SHIFT)) + bit_words(level_bits(dims, BLOCK_SHIFT))
}

/// Words a grid takes in the voxel buffer, voxels then occupancy.
pub fn grid_words(grid: &Grid<'_>) -> u32 {
    voxel_words(grid) + occupancy_words(grid.dims)
}

/// Builds the brick and block occupancy bits of a grid of `dims` whose
/// voxels are `materials`, x fastest, then y, then z: the words that follow
/// the grid's voxels in the voxel buffer. A row is read a brick at a time.
pub fn build_occupancy(dims: GridDims, materials: &[u8]) -> Vec<u32> {
    let brick_words = bit_words(level_bits(dims, BRICK_SHIFT)) as usize;
    let mut words = vec![0u32; occupancy_words(dims) as usize];
    let (bricks, blocks) = words.split_at_mut(brick_words);
    let brick_x = u64::from(cells_along(dims.x, BRICK_SHIFT));
    let brick_y = u64::from(cells_along(dims.y, BRICK_SHIFT));
    let block_x = u64::from(cells_along(dims.x, BLOCK_SHIFT));
    let block_y = u64::from(cells_along(dims.y, BLOCK_SHIFT));
    let set_bit = |level: &mut [u32], bit: u64| level[(bit >> 5) as usize] |= 1 << (bit & 31);
    for z in 0..dims.z {
        for y in 0..dims.y {
            let row_start = (z as usize * dims.y as usize + y as usize) * dims.x as usize;
            let Some(row) = materials.get(row_start..row_start + dims.x as usize) else {
                continue;
            };
            let brick_row =
                (u64::from(z >> BRICK_SHIFT) * brick_y + u64::from(y >> BRICK_SHIFT)) * brick_x;
            let block_row =
                (u64::from(z >> BLOCK_SHIFT) * block_y + u64::from(y >> BLOCK_SHIFT)) * block_x;
            for (brick, cells) in row.chunks(1 << BRICK_SHIFT).enumerate() {
                if cells.iter().any(|&material| material != 0) {
                    let brick = brick as u64;
                    set_bit(bricks, brick_row + brick);
                    set_bit(blocks, block_row + (brick >> (BLOCK_SHIFT - BRICK_SHIFT)));
                }
            }
        }
    }
    words
}

/// The most voxels of a grid whose voxels and occupancy words, which follow
/// each other in the voxel buffer, are written in one write: a blast makes
/// hundreds of pieces in a frame, and a write costs more than the bytes of a
/// small piece do.
const JOINED_VOXELS: usize = 1 << 16;

/// Voxels from which a grid's occupancy words are kept between updates, so
/// that an edit of the grid can be written where it changed alone. A smaller
/// grid is written whole, which costs little.
const PATCH_MIN_VOXELS: usize = 1 << 16;

/// The lowest and highest voxel of a box along each axis, kept inside a grid
/// of `dims`; none when the box lies outside it or is inverted.
fn clamped(dims: GridDims, cells: &VoxelBox) -> Option<([u32; 3], [u32; 3])> {
    let extent = [dims.x, dims.y, dims.z];
    let mut low = [0; 3];
    let mut high = [0; 3];
    for axis in 0..3 {
        if extent[axis] == 0 || cells.min[axis] >= extent[axis] {
            return None;
        }
        low[axis] = cells.min[axis];
        high[axis] = cells.max[axis].min(extent[axis] - 1);
        if high[axis] < low[axis] {
            return None;
        }
    }
    Some((low, high))
}

/// Sets or clears a bit of an occupancy level.
fn write_bit(level: &mut [u32], bit: u64, set: bool) {
    if let Some(word) = level.get_mut((bit >> 5) as usize) {
        if set {
            *word |= 1 << (bit & 31);
        } else {
            *word &= !(1 << (bit & 31));
        }
    }
}

/// Brings the occupancy words of a grid up to date with voxels that changed
/// inside `boxes` alone: the bricks the boxes touch are read again, and the
/// blocks that hold those bricks are worked out from their bricks. The words
/// are then those [`build_occupancy`] gives for `materials`. A box that lies
/// inside another, as the chips around a crater lie inside its box, is
/// passed over.
fn patch_occupancy(dims: GridDims, materials: &[u8], words: &mut [u32], boxes: &[VoxelBox]) {
    let brick_words = bit_words(level_bits(dims, BRICK_SHIFT)) as usize;
    if words.len() < brick_words {
        return;
    }
    let (bricks, blocks) = words.split_at_mut(brick_words);
    let brick_count = [
        cells_along(dims.x, BRICK_SHIFT),
        cells_along(dims.y, BRICK_SHIFT),
        cells_along(dims.z, BRICK_SHIFT),
    ];
    let block_count = [
        cells_along(dims.x, BLOCK_SHIFT),
        cells_along(dims.y, BLOCK_SHIFT),
    ];
    let brick_bit = |x: u32, y: u32, z: u32| {
        (u64::from(z) * u64::from(brick_count[1]) + u64::from(y)) * u64::from(brick_count[0])
            + u64::from(x)
    };
    let side = 1 << BRICK_SHIFT;
    let per_block = 1 << (BLOCK_SHIFT - BRICK_SHIFT);
    let clamped: Vec<([u32; 3], [u32; 3])> = boxes
        .iter()
        .filter_map(|cells| clamped(dims, cells))
        .collect();
    let inside = |inner: &([u32; 3], [u32; 3]), outer: &([u32; 3], [u32; 3])| {
        (0..3).all(|axis| outer.0[axis] <= inner.0[axis] && inner.1[axis] <= outer.1[axis])
    };
    let alone = |at: usize| {
        !clamped.iter().enumerate().any(|(other, cells)| {
            other != at
                && inside(&clamped[at], cells)
                && (other < at || !inside(cells, &clamped[at]))
        })
    };
    let mut solid: Vec<bool> = Vec::new();
    for &(low, high) in clamped
        .iter()
        .enumerate()
        .filter(|&(at, _)| alone(at))
        .map(|(_, cells)| cells)
    {
        let first = low[0] >> BRICK_SHIFT;
        let across =
            (first * side) as usize..(((high[0] >> BRICK_SHIFT) + 1) * side).min(dims.x) as usize;
        for z in low[2] >> BRICK_SHIFT..=high[2] >> BRICK_SHIFT {
            for y in low[1] >> BRICK_SHIFT..=high[1] >> BRICK_SHIFT {
                solid.clear();
                solid.resize(across.len().div_ceil(side as usize), false);
                for cell_z in z * side..((z + 1) * side).min(dims.z) {
                    for cell_y in y * side..((y + 1) * side).min(dims.y) {
                        let row =
                            (cell_z as usize * dims.y as usize + cell_y as usize) * dims.x as usize;
                        let Some(cells) = materials.get(row + across.start..row + across.end)
                        else {
                            continue;
                        };
                        for (brick, cells) in solid.iter_mut().zip(cells.chunks(side as usize)) {
                            *brick |= cells.iter().fold(0, |any, &material| any | material) != 0;
                        }
                    }
                }
                for (x, &solid) in (first..).zip(&solid) {
                    write_bit(bricks, brick_bit(x, y, z), solid);
                }
            }
        }
        for z in low[2] >> BLOCK_SHIFT..=high[2] >> BLOCK_SHIFT {
            for y in low[1] >> BLOCK_SHIFT..=high[1] >> BLOCK_SHIFT {
                for x in low[0] >> BLOCK_SHIFT..=high[0] >> BLOCK_SHIFT {
                    let solid =
                        (z * per_block..((z + 1) * per_block).min(brick_count[2])).any(|brick_z| {
                            (y * per_block..((y + 1) * per_block).min(brick_count[1])).any(
                                |brick_y| {
                                    (x * per_block..((x + 1) * per_block).min(brick_count[0])).any(
                                        |brick_x| {
                                            let bit = brick_bit(brick_x, brick_y, brick_z);
                                            bricks
                                                .get((bit >> 5) as usize)
                                                .is_some_and(|word| word & (1 << (bit & 31)) != 0)
                                        },
                                    )
                                },
                            )
                        });
                    let bit = (u64::from(z) * u64::from(block_count[1]) + u64::from(y))
                        * u64::from(block_count[0])
                        + u64::from(x);
                    write_bit(blocks, bit, solid);
                }
            }
        }
    }
}

/// The stretches of the occupancy words of a grid of `dims` that
/// [`patch_occupancy`] may change for `boxes`: the bricks, and then the
/// blocks, of the layers from the lowest through the highest the boxes
/// reach. None when no box lies in the grid.
fn occupancy_stretches(dims: GridDims, boxes: &[VoxelBox]) -> Vec<std::ops::Range<usize>> {
    let layers = boxes.iter().filter_map(|cells| clamped(dims, cells)).fold(
        None,
        |layers: Option<(u32, u32)>, (low, high)| {
            Some(layers.map_or((low[2], high[2]), |(first, last)| {
                (first.min(low[2]), last.max(high[2]))
            }))
        },
    );
    let Some((first, last)) = layers else {
        return Vec::new();
    };
    let brick_words = bit_words(level_bits(dims, BRICK_SHIFT)) as usize;
    let stretch = |shift: u32, base: usize| {
        let layer = u64::from(cells_along(dims.x, shift)) * u64::from(cells_along(dims.y, shift));
        let from = u64::from(first >> shift) * layer;
        let to = (u64::from(last >> shift) + 1) * layer - 1;
        base + (from >> 5) as usize..base + (to >> 5) as usize + 1
    };
    vec![stretch(BRICK_SHIFT, 0), stretch(BLOCK_SHIFT, brick_words)]
}

/// The changed voxels of the rows of grids, packed end to end, with where
/// each stretch of them goes in the voxel buffer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packed {
    /// The voxels, four to a little endian word.
    pub words: Vec<u32>,
    /// For each stretch: its first word in the voxel buffer, its first word
    /// among `words`, how many words it holds, and zero. No two stretches
    /// name the same word of the voxel buffer.
    pub stretches: Vec<[u32; 4]>,
}

/// Rows of the boxes of a grid from which its changed voxels are packed:
/// fewer are written as the layers of the boxes, which a few writes do.
const PACK_MIN_ROWS: usize = 256;

/// Rows of the boxes of a grid up to which its changed voxels are packed.
const PACK_MAX_ROWS: usize = 1 << 18;

/// The most words of one packed stretch: a longer run of words is cut, so
/// that no thread of the pass that puts them in place copies for long.
const PACK_STRETCH_WORDS: usize = 256;

/// Rows of the boxes of a grid from which its occupancy words are redone on
/// a thread of their own while its voxels are written: both read the rows
/// of the boxes, and for a hole in a building each takes a millisecond.
const SPLIT_ROWS: usize = 4096;

/// How many rows the boxes of a grid hold between them, a row once for each
/// box that holds it.
fn box_rows(grid: &Grid<'_>) -> usize {
    grid.changed
        .iter()
        .filter_map(|cells| clamped(grid.dims, cells))
        .map(|(low, high)| (high[2] - low[2] + 1) as usize * (high[1] - low[1] + 1) as usize)
        .sum()
}

/// Writes the voxels of the boxes of a grid whose voxels start at word
/// `first_word` of the voxel buffer: packed, when the buffer takes packed
/// rows and packing pays, and as the layers of the boxes otherwise.
fn write_changed(grid: &Grid<'_>, first_word: u32, voxels: &mut impl StoreBuffer) {
    let packs = voxels
        .packed()
        .is_some_and(|packed| pack_rows(grid, first_word, packed));
    if !packs {
        write_voxel_boxes(grid, u64::from(first_word) * 4, voxels);
    }
}

/// Packs the voxels of the rows of the boxes of a grid whose voxels start at
/// word `first_word` of the voxel buffer: for each row a box reaches, the
/// words from the first voxel a box holds of it through the last. Rows whose
/// words overlap or follow each other become one run, so a word is packed
/// once however many boxes hold it, and the last word of the grid is padded
/// with empty voxels. Returns false, and packs nothing, when the boxes hold
/// too few rows for packing to pay or too many to list.
fn pack_rows(grid: &Grid<'_>, first_word: u32, packed: &mut Packed) -> bool {
    let materials = grid.materials;
    let dims = grid.dims;
    let boxes: Vec<([u32; 3], [u32; 3])> = grid
        .changed
        .iter()
        .filter_map(|cells| clamped(dims, cells))
        .collect();
    if !(PACK_MIN_ROWS..=PACK_MAX_ROWS).contains(&box_rows(grid)) {
        return false;
    }
    let index = |x: u32, y: u32, z: u32| {
        x as usize + dims.x as usize * (y as usize + dims.y as usize * z as usize)
    };
    let (low, high) = boxes.iter().fold(
        ([u32::MAX; 2], [0; 2]),
        |(low, high), (box_low, box_high)| {
            (
                [low[0].min(box_low[1]), low[1].min(box_low[2])],
                [high[0].max(box_high[1]), high[1].max(box_high[2])],
            )
        },
    );
    let across = (high[0] - low[0] + 1) as usize;
    let mut reached = vec![(u32::MAX, 0_u32); across * (high[1] - low[1] + 1) as usize];
    for &(box_low, box_high) in &boxes {
        for z in box_low[2]..=box_high[2] {
            let layer = across * (z - low[1]) as usize;
            let first = layer + (box_low[1] - low[0]) as usize;
            let last = layer + (box_high[1] - low[0]) as usize;
            for row in &mut reached[first..=last] {
                *row = (row.0.min(box_low[0]), row.1.max(box_high[0]));
            }
        }
    }
    let spans = reached
        .iter()
        .enumerate()
        .filter(|(_, row)| row.0 <= row.1)
        .map(|(place, row)| {
            let y = low[0] + (place % across) as u32;
            let z = low[1] + (place / across) as u32;
            (index(row.0, y, z) / 4, index(row.1, y, z) / 4)
        });
    let mut pack = |first: usize, last: usize| {
        let mut start = first;
        while start <= last {
            let end = (start + PACK_STRETCH_WORDS - 1).min(last);
            let from = packed.words.len() as u32;
            let bytes =
                &materials[(start * 4).min(materials.len())..((end + 1) * 4).min(materials.len())];
            let (whole, rest) = bytes.as_chunks::<4>();
            packed
                .words
                .extend(whole.iter().map(|voxels| u32::from_le_bytes(*voxels)));
            if !rest.is_empty() {
                let mut padded = [0u8; 4];
                padded[..rest.len()].copy_from_slice(rest);
                packed.words.push(u32::from_le_bytes(padded));
            }
            let count = packed.words.len() as u32 - from;
            packed
                .stretches
                .push([first_word + start as u32, from, count, 0]);
            start = end + 1;
        }
    };
    let mut open: Option<(usize, usize)> = None;
    for (first, last) in spans {
        open = match open {
            Some((start, end)) if first <= end + 1 => Some((start, end.max(last))),
            Some((start, end)) => {
                pack(start, end);
                Some((first, last))
            }
            None => Some((first, last)),
        };
    }
    if let Some((start, end)) = open {
        pack(start, end);
    }
    true
}

/// Bytes that may lie between two stretches of voxels for them to be written
/// as one: sending that many voxels again costs less than another write.
const JOIN_GAP_BYTES: usize = 2048;

/// Writes the voxels of the boxes of a grid whose voxels start at byte
/// `offset` of the voxel buffer: for each layer of a box, the words from its
/// first voxel through its last. Stretches that overlap, as those of boxes
/// that do, or lie within [`JOIN_GAP_BYTES`] of each other are written as
/// one, so a voxel is sent once however many boxes hold it. The last word of
/// the grid is padded with empty voxels, as [`write_voxels`] pads it.
fn write_voxel_boxes(grid: &Grid<'_>, offset: u64, target: &mut impl StoreBuffer) {
    let materials = grid.materials;
    let dims = grid.dims;
    let index = |x: u32, y: u32, z: u32| {
        x as usize + dims.x as usize * (y as usize + dims.y as usize * z as usize)
    };
    let mut stretches: Vec<(usize, usize)> = grid
        .changed
        .iter()
        .filter_map(|cells| clamped(dims, cells))
        .flat_map(|(low, high)| {
            (low[2]..=high[2]).map(move |z| (index(low[0], low[1], z), index(high[0], high[1], z)))
        })
        .collect();
    stretches.sort_unstable();
    let mut write = |first: usize, last: usize| {
        let start = first & !3;
        let end = ((last | 3) + 1).min(materials.len());
        let whole = if end == materials.len() {
            end & !3
        } else {
            end
        };
        if start < whole {
            target.write_bytes(offset + start as u64, &materials[start..whole]);
        }
        if whole.max(start) < end {
            let rest = &materials[whole.max(start)..end];
            let mut last = [0u8; 4];
            last[..rest.len()].copy_from_slice(rest);
            target.write_bytes(offset + whole.max(start) as u64, &last);
        }
    };
    let mut open: Option<(usize, usize)> = None;
    for (first, last) in stretches {
        open = match open {
            Some((start, end)) if first <= end + JOIN_GAP_BYTES => Some((start, end.max(last))),
            Some((start, end)) => {
                write(start, end);
                Some((first, last))
            }
            None => Some((first, last)),
        };
    }
    if let Some((start, end)) = open {
        write(start, end);
    }
}

/// The reciprocal of a column's squared length, or zero for a degenerate one.
fn inverse_column(column: Vec3) -> f32 {
    let square = column.dot(column);
    if square > 0.0 { 1.0 / square } else { 0.0 }
}

/// The record of a grid drawn at its render transform.
pub fn record_of(grid: &Grid<'_>, voxel_word_offset: u32, palette_offset: u32) -> GridRecord {
    let dims = grid.dims;
    let basis = grid.transform.basis;
    GridRecord {
        origin: grid.transform.origin.to_array(),
        voxel_word_offset,
        dims: [dims.x, dims.y, dims.z],
        palette_offset,
        basis_x: basis.x.to_array(),
        inverse_x: inverse_column(basis.x),
        basis_y: basis.y.to_array(),
        inverse_y: inverse_column(basis.y),
        basis_z: basis.z.to_array(),
        inverse_z: inverse_column(basis.z),
        dissolve: dissolve_of(grid.fade),
        padding: [0; 3],
    }
}

/// The world space box around a grid at its render transform.
pub fn world_bounds(record: &GridRecord) -> (Vec3, Vec3) {
    let voxel = VOXEL_SIZE_METERS;
    let edges = [
        Vec3::from_array(record.basis_x) * (record.dims[0] as f32 * voxel),
        Vec3::from_array(record.basis_y) * (record.dims[1] as f32 * voxel),
        Vec3::from_array(record.basis_z) * (record.dims[2] as f32 * voxel),
    ];
    let origin = Vec3::from_array(record.origin);
    let (mut low, mut high) = (origin, origin);
    for edge in edges {
        low = Vec3::new(
            low.x + select_min_zero(edge.x),
            low.y + select_min_zero(edge.y),
            low.z + select_min_zero(edge.z),
        );
        high = Vec3::new(
            high.x + select_max(edge.x, 0.0),
            high.y + select_max(edge.y, 0.0),
            high.z + select_max(edge.z, 0.0),
        );
    }
    (low, high)
}

/// `std::min(value, 0.0F)`.
fn select_min_zero(value: f32) -> f32 {
    voxel_math::select_min(value, 0.0)
}

/// Where one grid's data sits in the shared buffers.
#[derive(Clone, Copy, Debug)]
struct Slot {
    /// The generation of the grid the slot belongs to.
    generation: u32,
    /// The update that last saw the grid.
    seen: u64,
    /// Word offset of the grid's voxels and occupancy.
    voxel_offset: u32,
    /// Words the grid's voxels and occupancy take.
    voxel_len: u32,
    /// Index of the grid's palette, in palettes.
    palette: u32,
    /// The content version the buffers hold.
    version: u64,
}

/// Bytes one grid's palette takes in the palette buffer.
pub const PALETTE_BYTES: u64 = PALETTE_SIZE as u64 * std::mem::size_of::<PaletteEntry>() as u64;

/// The voxel and palette buffers of every grid, kept resident between frames:
/// each grid owns a slot that is written only when the grid appears or its
/// contents change, and returned to a free list when the grid goes away, so
/// streaming grids in and out costs only the grids that moved. The buffers
/// have a largest size; a grid that does not fit below it gets no slot, and is
/// tried again at every update until room is freed.
///
/// Slots are kept by the index of the grid's handle, so an update finds the
/// slot of a grid without hashing: a frame of a hundred thousand grids that
/// did not change costs a pass over them and nothing else.
#[derive(Default)]
pub struct GridStore {
    /// The slot of the grid of each handle index, when it has one.
    slots: Vec<Option<Slot>>,
    /// How many grids have a slot.
    held: usize,
    /// The number of updates made, which marks the slots an update saw.
    round: u64,
    /// Free voxel ranges as `(offset, len)` in words, sorted by offset.
    free_voxels: Vec<(u32, u32)>,
    /// Free palette indices.
    free_palettes: Vec<u32>,
    /// Words in use or freed below this mark.
    voxel_end: u32,
    /// Palettes in use or freed below this mark.
    palette_end: u32,
    /// The palette at each palette index, while a grid reads it.
    shared: Vec<Option<SharedPalette>>,
    /// The palette indices of each hash of palette entries.
    by_hash: HashMap<u64, Vec<u32>>,
    /// The occupancy words the voxel buffer holds for each grid of at least
    /// [`PATCH_MIN_VOXELS`] voxels, by handle index.
    occupancy: HashMap<u32, Vec<u32>>,
}

/// A palette of the palette buffer and how many grids read it. Grids whose
/// palettes hold the same entries read one palette between them, so the
/// fragments of a body take no palette room of their own.
#[derive(Clone, Debug)]
struct SharedPalette {
    /// The entries as the buffer holds them.
    entries: Vec<PaletteEntry>,
    /// The hash of the entries.
    hash: u64,
    /// The grids that read the palette.
    users: u32,
}

/// Converts a palette to the entries the shaders read, padded to a whole
/// palette.
fn palette_entries(palette: &[Material]) -> Vec<PaletteEntry> {
    let mut entries: Vec<PaletteEntry> = palette
        .iter()
        .take(PALETTE_SIZE)
        .map(PaletteEntry::of)
        .collect();
    entries.resize(PALETTE_SIZE, PaletteEntry::default_entry());
    entries
}

/// Hashes the entries of a palette.
fn hash_entries(entries: &[PaletteEntry]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytemuck::cast_slice(entries));
    hasher.finish()
}

/// The palette the latest changed grid of an update took, by the memory its
/// palette lies in: grids of one update whose palettes are one slice hold the
/// same materials, so the next grid takes the palette without converting its
/// own.
#[derive(Clone, Copy)]
struct LastPalette {
    /// Where the materials of the palette start.
    start: *const Material,
    /// How many materials it has.
    len: usize,
    /// The palette index it was given.
    index: u32,
}

/// What a store update did to the buffers.
#[derive(Clone, Copy, Debug, Default)]
pub struct StoreChange {
    /// Whether any grid's slot or contents changed.
    pub contents: bool,
    /// Whether a buffer was replaced, so bind groups must be rebuilt.
    pub replaced: bool,
    /// Grids that got no slot because a buffer is full.
    pub refused: u32,
    /// Bytes of the voxel buffer the grids without a slot would take.
    pub refused_bytes: u64,
}

/// Buffers the store writes into.
pub trait StoreBuffer {
    /// The largest size in bytes the buffer may grow to.
    fn limit_bytes(&self) -> u64;
    /// Grows the buffer to hold `bytes`, which are within the limit, keeping
    /// its contents. Returns whether it was replaced.
    fn reserve_bytes(&mut self, bytes: u64) -> bool;
    /// Writes `bytes` at byte `offset`, inside what was reserved.
    fn write_bytes(&mut self, offset: u64, bytes: &[u8]);
    /// Where the store packs the rows of a large grid that changed, when
    /// the buffer can put packed rows in place itself, which costs it the
    /// voxels that changed and not the rows they lie in; none when it
    /// cannot, and the rows are written through [`StoreBuffer::write_bytes`].
    fn packed(&mut self) -> Option<&mut Packed> {
        None
    }
}

/// The words of voxels a buffer limited to `limit_bytes` holds, which a word
/// offset must also be able to name.
fn voxel_word_limit(limit_bytes: u64) -> u32 {
    u32::try_from(limit_bytes / 4).unwrap_or(u32::MAX)
}

/// The palettes a buffer limited to `limit_bytes` holds, which an entry offset
/// must also be able to name.
fn palette_limit(limit_bytes: u64) -> u32 {
    let nameable = u32::MAX / PALETTE_SIZE as u32;
    u32::try_from(limit_bytes / PALETTE_BYTES).map_or(nameable, |held| held.min(nameable))
}

impl GridStore {
    /// Takes `len` words from the free list, or from the end while that stays
    /// within `limit` words. None when neither has room.
    fn allocate_voxels(&mut self, len: u32, limit: u32) -> Option<u32> {
        if let Some(index) = self.free_voxels.iter().position(|&(_, free)| free >= len) {
            let (offset, free) = self.free_voxels[index];
            if free == len {
                self.free_voxels.remove(index);
            } else {
                self.free_voxels[index] = (offset + len, free - len);
            }
            return Some(offset);
        }
        let offset = self.voxel_end;
        let end = offset.checked_add(len).filter(|&end| end <= limit)?;
        self.voxel_end = end;
        Some(offset)
    }

    /// Returns a voxel range to the free list, merging it with its neighbours
    /// and trimming the end mark.
    fn free_voxels(&mut self, offset: u32, len: u32) {
        let index = self
            .free_voxels
            .partition_point(|&(start, _)| start < offset);
        self.free_voxels.insert(index, (offset, len));
        if index + 1 < self.free_voxels.len() {
            let (start, size) = self.free_voxels[index];
            let (next, next_size) = self.free_voxels[index + 1];
            if start + size == next {
                self.free_voxels[index].1 = size + next_size;
                self.free_voxels.remove(index + 1);
            }
        }
        if index > 0 {
            let (before, before_size) = self.free_voxels[index - 1];
            let (start, size) = self.free_voxels[index];
            if before + before_size == start {
                self.free_voxels[index - 1].1 = before_size + size;
                self.free_voxels.remove(index);
            }
        }
        if let Some(&(start, size)) = self.free_voxels.last()
            && start + size == self.voxel_end
        {
            self.voxel_end = start;
            self.free_voxels.pop();
        }
    }

    /// Takes a palette index from the free list, or from the end while that
    /// stays within `limit` palettes. None when neither has room.
    fn allocate_palette(&mut self, limit: u32) -> Option<u32> {
        if let Some(index) = self.free_palettes.pop() {
            return Some(index);
        }
        if self.palette_end >= limit {
            return None;
        }
        self.palette_end += 1;
        Some(self.palette_end - 1)
    }

    /// Gives a grid the palette that holds `entries`: one a grid already
    /// reads, or a new one while that stays within `limit` palettes. Returns
    /// its index and whether it is new, so that it must be written, or none
    /// when there is no room.
    fn acquire_palette(&mut self, entries: Vec<PaletteEntry>, limit: u32) -> Option<(u32, bool)> {
        let hash = hash_entries(&entries);
        let found = self.by_hash.get(&hash).and_then(|indices| {
            indices.iter().copied().find(|&index| {
                self.shared[index as usize]
                    .as_ref()
                    .is_some_and(|palette| palette.entries == entries)
            })
        });
        if let Some(index) = found {
            self.retain_palette(index);
            return Some((index, false));
        }
        let index = self.allocate_palette(limit)?;
        if self.shared.len() <= index as usize {
            self.shared.resize(index as usize + 1, None);
        }
        self.shared[index as usize] = Some(SharedPalette {
            entries,
            hash,
            users: 1,
        });
        self.by_hash.entry(hash).or_default().push(index);
        Some((index, true))
    }

    /// Counts one more grid that reads a palette.
    fn retain_palette(&mut self, index: u32) {
        if let Some(Some(palette)) = self.shared.get_mut(index as usize) {
            palette.users += 1;
        }
    }

    /// Counts one grid fewer that reads a palette, and frees the palette when
    /// that was the last.
    fn release_palette(&mut self, index: u32) {
        let Some(entry) = self.shared.get_mut(index as usize) else {
            return;
        };
        let Some(palette) = entry.as_mut() else {
            return;
        };
        palette.users -= 1;
        if palette.users > 0 {
            return;
        }
        let hash = palette.hash;
        *entry = None;
        if let Some(indices) = self.by_hash.get_mut(&hash) {
            indices.retain(|&held| held != index);
            if indices.is_empty() {
                self.by_hash.remove(&hash);
            }
        }
        self.free_palettes.push(index);
    }

    /// Bytes of the voxel buffer in use: up to the end of the last slot, the
    /// free ranges before it included.
    pub fn voxel_bytes(&self) -> u64 {
        u64::from(self.voxel_end) * 4
    }

    /// The slot of a grid, when it has one.
    fn slot(&self, handle: GridHandle) -> Option<&Slot> {
        self.slots
            .get(handle.index as usize)?
            .as_ref()
            .filter(|slot| slot.generation == handle.generation)
    }

    /// Takes the slot at a handle index away, whichever grid holds it, and
    /// returns it without freeing what it names.
    fn take_slot(&mut self, index: usize) -> Option<Slot> {
        let slot = self.slots.get_mut(index)?.take()?;
        self.held -= 1;
        self.occupancy.remove(&(index as u32));
        Some(slot)
    }

    /// Returns the voxels of a slot to the free list and stops reading its
    /// palette.
    fn release(&mut self, slot: &Slot) {
        self.free_voxels(slot.voxel_offset, slot.voxel_len);
        self.release_palette(slot.palette);
    }

    /// Gives a grid of `len` words a slot, in place of the slot it had, whose
    /// palette the caller releases. The slot reads no palette and holds no
    /// version until the caller gives it both. Returns false, leaving the
    /// grid without a slot, when the voxel buffer has no room within `limit`
    /// words.
    fn place(&mut self, handle: GridHandle, len: u32, limit: u32) -> bool {
        let index = handle.index as usize;
        if let Some(slot) = self.take_slot(index) {
            self.free_voxels(slot.voxel_offset, slot.voxel_len);
        }
        let Some(voxel_offset) = self.allocate_voxels(len, limit) else {
            return false;
        };
        if self.slots.len() <= index {
            self.slots.resize(index + 1, None);
        }
        self.slots[index] = Some(Slot {
            generation: handle.generation,
            seen: self.round,
            voxel_offset,
            voxel_len: len,
            palette: u32::MAX,
            version: 0,
        });
        self.held += 1;
        true
    }

    /// Gives a grid whose contents changed the palette that holds its
    /// materials and counts the grid as reading it, or returns none when the
    /// palette buffer has no room within `limit` palettes. `last` is the
    /// palette the changed grid before it took, which is taken again without
    /// converting anything when both grids' palettes are one slice, and
    /// `written` collects the palettes that are new.
    fn take_palette(
        &mut self,
        palette: &[Material],
        last: &mut Option<LastPalette>,
        written: &mut Vec<u32>,
        limit: u32,
    ) -> Option<u32> {
        let reused = last.filter(|taken| {
            std::ptr::eq(taken.start, palette.as_ptr()) && taken.len == palette.len()
        });
        let index = match reused {
            Some(taken) => {
                self.retain_palette(taken.index);
                taken.index
            }
            None => {
                let (index, new) = self.acquire_palette(palette_entries(palette), limit)?;
                if new {
                    written.push(index);
                }
                index
            }
        };
        *last = Some(LastPalette {
            start: palette.as_ptr(),
            len: palette.len(),
            index,
        });
        Some(index)
    }

    /// Frees the slots of the grids that are not among `grids`: those whose
    /// handle index now names another grid, and those no grid of the update
    /// names. Returns whether any slot was freed.
    fn release_gone(&mut self, grids: &[Grid<'_>]) -> bool {
        let mut freed = false;
        let mut seen = 0;
        for grid in grids {
            let index = grid.handle.index as usize;
            match self.slots.get_mut(index).and_then(Option::as_mut) {
                Some(slot) if slot.generation == grid.handle.generation => {
                    if slot.seen != self.round {
                        slot.seen = self.round;
                        seen += 1;
                    }
                }
                Some(_) => {
                    if let Some(slot) = self.take_slot(index) {
                        self.release(&slot);
                        freed = true;
                    }
                }
                None => {}
            }
        }
        if seen == self.held {
            return freed;
        }
        for index in 0..self.slots.len() {
            if self.slots[index].is_some_and(|slot| slot.seen != self.round)
                && let Some(slot) = self.take_slot(index)
            {
                self.release(&slot);
                freed = true;
            }
        }
        freed
    }

    /// Brings the buffers up to date with `grids` and returns their records,
    /// in the order of `grids`: [`GridStore::plan`], then
    /// [`GridStore::write`].
    #[cfg(test)]
    pub fn update(
        &mut self,
        grids: &[Grid<'_>],
        voxels: &mut impl StoreBuffer,
        palettes: &mut impl StoreBuffer,
    ) -> (Vec<Option<GridRecord>>, StoreChange) {
        let (records, change, pending) = self.plan(grids, voxels, palettes);
        self.write(grids, pending, voxels);
        (records, change)
    }

    /// Gives every grid of `grids` its place in the buffers, grows the
    /// buffers to hold them and writes the palettes, and returns the records
    /// of the grids, in the order of `grids`, with the grids whose voxels
    /// [`GridStore::write`] has yet to write. A grid that fits neither a free
    /// range nor the room left below a buffer's limit has no record: it holds
    /// no slot, is counted in the change, and is tried again by the next
    /// update. Nothing is reserved or written past a buffer's limit.
    ///
    /// A grid whose contents changed is given the palette that holds its
    /// materials, which it shares with every other grid of the same
    /// materials; a palette is written when the first grid takes it.
    pub fn plan(
        &mut self,
        grids: &[Grid<'_>],
        voxels: &mut impl StoreBuffer,
        palettes: &mut impl StoreBuffer,
    ) -> (Vec<Option<GridRecord>>, StoreChange, Pending) {
        let limits = (
            voxel_word_limit(voxels.limit_bytes()),
            palette_limit(palettes.limit_bytes()),
        );
        let mut change = StoreChange::default();
        self.round += 1;
        change.contents = self.release_gone(grids);

        let mut dirty = Vec::new();
        let mut bytes = 0;
        let mut written = Vec::new();
        let mut last: Option<LastPalette> = None;
        for (index, grid) in grids.iter().enumerate() {
            let len = grid_words(grid);
            let slot_index = grid.handle.index as usize;
            let held = self.slots.get(slot_index).copied().flatten();
            if held.is_some_and(|slot| slot.voxel_len == len && slot.version == grid.version) {
                continue;
            }
            let has_room = match held {
                Some(slot) if slot.voxel_len == len => true,
                _ => {
                    change.contents |= held.is_some();
                    self.place(grid.handle, len, limits.0)
                }
            };
            let palette = if has_room {
                self.take_palette(grid.palette, &mut last, &mut written, limits.1)
            } else {
                None
            };
            match (palette, self.slots.get_mut(slot_index)) {
                (Some(palette), Some(Some(slot))) => {
                    slot.palette = palette;
                    slot.version = grid.version;
                    let patch = !grid.changed.is_empty()
                        && held.is_some_and(|before| {
                            before.voxel_len == len && before.version == grid.changed_since
                        });
                    bytes += if patch {
                        grid.changed
                            .iter()
                            .filter_map(|cells| clamped(grid.dims, cells))
                            .map(|(low, high)| {
                                (high[2] - low[2] + 1) as usize
                                    * (high[1] - low[1] + 1) as usize
                                    * grid.dims.x as usize
                            })
                            .sum()
                    } else {
                        grid.materials.len()
                    };
                    dirty.push((index, patch));
                }
                _ => {
                    if let Some(slot) = self.take_slot(slot_index) {
                        self.free_voxels(slot.voxel_offset, slot.voxel_len);
                        change.contents |= held.is_some();
                    }
                    change.refused += 1;
                    change.refused_bytes += u64::from(len) * 4;
                }
            }
            if let Some(slot) = held {
                self.release_palette(slot.palette);
            }
        }

        let voxel_bytes = self.voxel_bytes();
        let palette_bytes = u64::from(self.palette_end) * PALETTE_BYTES;
        let grew_voxels = voxels.reserve_bytes(voxel_bytes);
        let grew_palettes = palettes.reserve_bytes(palette_bytes);
        change.replaced = grew_voxels || grew_palettes;
        change.contents |= !dirty.is_empty();

        for palette in written {
            if let Some(Some(shared)) = self.shared.get(palette as usize) {
                palettes.write_bytes(
                    u64::from(palette) * PALETTE_BYTES,
                    bytemuck::cast_slice(&shared.entries),
                );
            }
        }
        let records = grids
            .iter()
            .map(|grid| {
                self.slot(grid.handle).map(|slot| {
                    record_of(grid, slot.voxel_offset, slot.palette * PALETTE_SIZE as u32)
                })
            })
            .collect();
        (records, change, Pending { dirty, bytes })
    }

    /// Writes the voxels and the occupancy words of the grids a plan left to
    /// write, `grids` being the grids the plan was made of. It reads the
    /// places the plan gave them and writes nothing else, so it may run
    /// beside whatever goes on with the records.
    ///
    /// A grid that names the boxes its voxels changed in, and whose
    /// occupancy words are kept, has the voxels of the boxes written and the
    /// stretch of its occupancy words the layers of the boxes take; any
    /// other is written whole.
    pub fn write(&mut self, grids: &[Grid<'_>], pending: Pending, voxels: &mut impl StoreBuffer) {
        let mut words = Vec::new();
        let mut joined: Vec<u8> = Vec::new();
        for (index, patch) in pending.dirty {
            let Some(grid) = grids.get(index) else {
                continue;
            };
            let Some(slot) = self.slot(grid.handle).copied() else {
                continue;
            };
            let offset = u64::from(slot.voxel_offset) * 4;
            let occupancy_offset = offset + u64::from(voxel_words(grid)) * 4;
            let kept = self.occupancy.get_mut(&grid.handle.index).filter(|kept| {
                patch
                    && cfg!(target_endian = "little")
                    && kept.len() == occupancy_words(grid.dims) as usize
            });
            if let Some(kept) = kept {
                if box_rows(grid) >= SPLIT_ROWS {
                    std::thread::scope(|scope| {
                        let patching = scope.spawn(|| {
                            patch_occupancy(grid.dims, grid.materials, kept, grid.changed);
                        });
                        write_changed(grid, slot.voxel_offset, voxels);
                        if let Err(panic) = patching.join() {
                            std::panic::resume_unwind(panic);
                        }
                    });
                } else {
                    write_changed(grid, slot.voxel_offset, voxels);
                    patch_occupancy(grid.dims, grid.materials, kept, grid.changed);
                }
                for stretch in occupancy_stretches(grid.dims, grid.changed) {
                    if let Some(changed) = kept.get(stretch.clone()) {
                        voxels.write_bytes(
                            occupancy_offset + stretch.start as u64 * 4,
                            bytemuck::cast_slice(changed),
                        );
                    }
                }
                continue;
            }
            let built;
            let occupancy = match grid.occupancy {
                Some(prebuilt) if prebuilt.len() == occupancy_words(grid.dims) as usize => prebuilt,
                _ => {
                    built = build_occupancy(grid.dims, grid.materials);
                    &built
                }
            };
            if cfg!(target_endian = "little") && grid.materials.len() <= JOINED_VOXELS {
                joined.clear();
                joined.extend_from_slice(grid.materials);
                joined.resize(voxel_words(grid) as usize * 4, 0);
                joined.extend_from_slice(bytemuck::cast_slice(occupancy));
                voxels.write_bytes(offset, &joined);
            } else {
                write_voxels(grid.materials, offset, voxels, &mut words);
                voxels.write_bytes(occupancy_offset, bytemuck::cast_slice(occupancy));
            }
            if grid.materials.len() >= PATCH_MIN_VOXELS {
                self.occupancy.insert(grid.handle.index, occupancy.to_vec());
            } else {
                self.occupancy.remove(&grid.handle.index);
            }
        }
    }
}

/// The grids a plan of the store left to write.
#[derive(Debug, Default)]
pub struct Pending {
    /// The place of each grid among the grids of the plan, with whether the
    /// boxes it changed in are written and not the whole of it.
    dirty: Vec<(usize, bool)>,
    /// About how many bytes the writes copy.
    bytes: usize,
}

impl Pending {
    /// About how many bytes writing the grids copies.
    pub const fn bytes(&self) -> usize {
        self.bytes
    }
}

/// Writes the voxels of a grid at byte `offset` of the voxel buffer, four to
/// a little endian word, the last word padded with empty voxels. Where words
/// are little endian in memory the voxels are those words already and are
/// written as they are; elsewhere they are packed into `words` first.
fn write_voxels(
    materials: &[u8],
    offset: u64,
    target: &mut impl StoreBuffer,
    words: &mut Vec<u32>,
) {
    if cfg!(target_endian = "little") {
        let (whole, rest) = materials.split_at(materials.len() & !3);
        target.write_bytes(offset, whole);
        if !rest.is_empty() {
            let mut last = [0u8; 4];
            last[..rest.len()].copy_from_slice(rest);
            target.write_bytes(offset + whole.len() as u64, &last);
        }
        return;
    }
    words.clear();
    pack_voxels(materials, words);
    target.write_bytes(offset, bytemuck::cast_slice(words));
}

/// Appends voxels, four to a little endian word.
fn pack_voxels(materials: &[u8], words: &mut Vec<u32>) {
    words.extend(materials.chunks(4).map(|chunk| {
        let mut bytes = [0u8; 4];
        bytes[..chunk.len()].copy_from_slice(chunk);
        u32::from_le_bytes(bytes)
    }));
}

#[cfg(test)]
mod tests {
    //! The store against buffers with a largest size, and the packing of a
    //! grid's fade.

    use voxel_math::Transform;

    use super::{
        DISSOLVE_COMPLEMENT, DISSOLVE_LEVEL_MASK, DISSOLVE_NO_CAST, FADE_LEVELS, GridRecord,
        GridStore, PALETTE_BYTES, StoreBuffer, dissolve_of, record_of,
    };
    use crate::frame::{Grid, GridDims, GridFade, GridHandle, Material};

    /// Voxels along each side of the test grids.
    const SIDE: u32 = 8;

    /// Bytes one test grid takes in the voxel buffer: 128 words of voxels and
    /// one word for each occupancy level.
    const GRID_BYTES: u64 = 520;

    /// A buffer in memory that fails the test when the store passes its limit.
    struct Memory {
        /// What was written.
        bytes: Vec<u8>,
        /// The largest size in bytes.
        limit: u64,
        /// How many bytes the writes so far carried.
        written: usize,
    }

    impl Memory {
        /// An empty buffer of at most `limit` bytes.
        fn new(limit: u64) -> Self {
            Self {
                bytes: Vec::new(),
                limit,
                written: 0,
            }
        }
    }

    impl StoreBuffer for Memory {
        /// The limit given at creation.
        fn limit_bytes(&self) -> u64 {
            self.limit
        }

        /// Grows to `bytes`, which must be within the limit.
        fn reserve_bytes(&mut self, bytes: u64) -> bool {
            assert!(bytes <= self.limit, "reserved {bytes} over {}", self.limit);
            let grows = bytes as usize > self.bytes.len();
            if grows {
                self.bytes.resize(bytes as usize, 0);
            }
            grows
        }

        /// Copies `bytes` in, which must lie inside what was reserved.
        fn write_bytes(&mut self, offset: u64, bytes: &[u8]) {
            let start = offset as usize;
            assert!(
                start + bytes.len() <= self.bytes.len(),
                "write out of bounds"
            );
            self.bytes[start..start + bytes.len()].copy_from_slice(bytes);
            self.written += bytes.len();
        }
    }

    /// The voxels of a test grid, all of material `fill`.
    fn voxels(fill: u8) -> Vec<u8> {
        vec![fill; (SIDE * SIDE * SIDE) as usize]
    }

    /// A test grid named by `index` over `materials`.
    fn grid(index: u32, materials: &[u8]) -> Grid<'_> {
        Grid {
            handle: GridHandle {
                index,
                generation: 1,
            },
            dims: GridDims {
                x: SIDE,
                y: SIDE,
                z: SIDE,
            },
            transform: Transform::IDENTITY,
            materials,
            palette: &[],
            version: 1,
            transform_version: 1,
            fade: GridFade::OPAQUE,
            occupancy: None,
            changed: &[],
            changed_since: 0,
        }
    }

    /// A grid that does not fit is refused while the others keep their slots,
    /// and is accepted once a grid that went away frees room.
    #[test]
    fn refuses_a_grid_over_the_limit_and_accepts_it_when_room_frees() {
        let (first, second, third) = (voxels(1), voxels(2), voxels(3));
        let mut store = GridStore::default();
        let mut voxel_buffer = Memory::new(GRID_BYTES * 2 + 60);
        let mut palettes = Memory::new(PALETTE_BYTES * 8);

        let all = [grid(1, &first), grid(2, &second), grid(3, &third)];
        let (records, change) = store.update(&all, &mut voxel_buffer, &mut palettes);
        assert_eq!(change.refused, 1);
        assert_eq!(change.refused_bytes, GRID_BYTES);
        assert_eq!(store.voxel_bytes(), GRID_BYTES * 2);
        let offsets: Vec<Option<u32>> = records
            .iter()
            .map(|record| record.map(|record| record.voxel_word_offset))
            .collect();
        assert_eq!(offsets, [Some(0), Some(130), None]);

        let (again, change) = store.update(&all, &mut voxel_buffer, &mut palettes);
        assert_eq!(change.refused, 1);
        assert!(!change.contents && !change.replaced);
        assert_eq!(again[0], records[0]);
        assert_eq!(again[1], records[1]);
        assert!(again[2].is_none());

        let fewer = [grid(1, &first), grid(3, &third)];
        let (records, change) = store.update(&fewer, &mut voxel_buffer, &mut palettes);
        assert_eq!(change.refused, 0);
        assert_eq!(change.refused_bytes, 0);
        assert!(change.contents);
        assert_eq!(records[0].map(|record| record.voxel_word_offset), Some(0));
        assert_eq!(records[1].map(|record| record.voxel_word_offset), Some(130));
        assert_eq!(voxel_buffer.bytes[GRID_BYTES as usize], 3);
        assert_eq!(voxel_buffer.bytes[0], 1);
    }

    /// A grid larger than the whole buffer may be is refused without anything
    /// being reserved for it.
    #[test]
    fn refuses_a_grid_larger_than_the_buffer() {
        let materials = voxels(1);
        let mut store = GridStore::default();
        let mut voxel_buffer = Memory::new(GRID_BYTES - 4);
        let mut palettes = Memory::new(PALETTE_BYTES * 8);
        let (records, change) =
            store.update(&[grid(1, &materials)], &mut voxel_buffer, &mut palettes);
        assert!(records[0].is_none());
        assert_eq!(change.refused, 1);
        assert_eq!(store.voxel_bytes(), 0);
        assert!(voxel_buffer.bytes.is_empty() && palettes.bytes.is_empty());
    }

    /// A grid the palette buffer has no room for is refused and gives its
    /// voxel words back.
    #[test]
    fn refuses_a_grid_without_a_palette() {
        let (first, second) = (voxels(1), voxels(2));
        let glowing = [Material {
            emissive: 1.0,
            ..Material::default()
        }];
        let mut store = GridStore::default();
        let mut voxel_buffer = Memory::new(GRID_BYTES * 8);
        let mut palettes = Memory::new(PALETTE_BYTES);
        let mut other = grid(2, &second);
        other.palette = &glowing;
        let both = [grid(1, &first), other];
        let (records, change) = store.update(&both, &mut voxel_buffer, &mut palettes);
        assert!(records[0].is_some() && records[1].is_none());
        assert_eq!(change.refused, 1);
        assert_eq!(store.voxel_bytes(), GRID_BYTES);

        let (records, change) = store.update(&[other], &mut voxel_buffer, &mut palettes);
        assert!(records[0].is_some());
        assert_eq!(change.refused, 0);
    }

    /// Grids of the same materials read one palette, a grid whose materials
    /// change takes a palette of its own, and the palette is written again
    /// only for the grid that changed.
    #[test]
    fn grids_of_the_same_materials_share_a_palette() {
        let (first, second) = (voxels(1), voxels(2));
        let glowing = [Material {
            emissive: 1.0,
            ..Material::default()
        }];
        let mut store = GridStore::default();
        let mut voxel_buffer = Memory::new(GRID_BYTES * 8);
        let mut palettes = Memory::new(PALETTE_BYTES * 8);
        let both = [grid(1, &first), grid(2, &second)];
        let (records, _) = store.update(&both, &mut voxel_buffer, &mut palettes);
        let offsets = |records: &[Option<GridRecord>]| -> Vec<Option<u32>> {
            records
                .iter()
                .map(|record| record.map(|record| record.palette_offset))
                .collect()
        };
        assert_eq!(offsets(&records), [Some(0), Some(0)]);
        assert_eq!(palettes.bytes.len() as u64, PALETTE_BYTES);

        let mut changed = grid(2, &second);
        changed.palette = &glowing;
        changed.version = 2;
        let (records, _) = store.update(
            &[grid(1, &first), changed],
            &mut voxel_buffer,
            &mut palettes,
        );
        assert_eq!(
            offsets(&records),
            [Some(0), Some(crate::frame::PALETTE_SIZE as u32)]
        );
        let emissive = bytemuck::bytes_of(&1.0_f32);
        assert_eq!(
            &palettes.bytes[PALETTE_BYTES as usize + 12..PALETTE_BYTES as usize + 16],
            emissive
        );
        assert_eq!(&palettes.bytes[12..16], bytemuck::bytes_of(&0.0_f32));

        let mut back = grid(2, &second);
        back.version = 3;
        let (records, _) = store.update(&[grid(1, &first), back], &mut voxel_buffer, &mut palettes);
        assert_eq!(offsets(&records), [Some(0), Some(0)]);
    }

    /// A grid that outgrows the room left loses its slot rather than keeping
    /// one of the wrong size, and gets one again when it fits.
    #[test]
    fn refuses_a_grid_that_outgrew_the_buffer() {
        let small = voxels(1);
        let large = vec![1u8; (SIDE * SIDE * SIDE * 2) as usize];
        let mut store = GridStore::default();
        let mut voxel_buffer = Memory::new(GRID_BYTES + 8);
        let mut palettes = Memory::new(PALETTE_BYTES * 8);
        let (records, _) = store.update(&[grid(1, &small)], &mut voxel_buffer, &mut palettes);
        assert!(records[0].is_some());

        let mut grown = grid(1, &large);
        grown.dims.z = SIDE * 2;
        let (records, change) = store.update(&[grown], &mut voxel_buffer, &mut palettes);
        assert!(records[0].is_none());
        assert_eq!(change.refused, 1);
        assert_eq!(store.voxel_bytes(), 0);

        let (records, change) = store.update(&[grid(1, &small)], &mut voxel_buffer, &mut palettes);
        assert!(records[0].is_some());
        assert_eq!(change.refused, 0);
    }

    /// A grid that takes the handle index of a grid that went away gets that
    /// grid's room and its own contents, and a grid no update names any more
    /// gives its room back while the others keep theirs.
    #[test]
    fn a_reused_handle_index_replaces_the_grid_that_held_it() {
        let (first, second, third) = (voxels(1), voxels(2), voxels(3));
        let mut store = GridStore::default();
        let mut voxel_buffer = Memory::new(GRID_BYTES * 8);
        let mut palettes = Memory::new(PALETTE_BYTES * 8);
        let both = [grid(1, &first), grid(2, &second)];
        let (records, _) = store.update(&both, &mut voxel_buffer, &mut palettes);
        assert_eq!(records[1].map(|record| record.voxel_word_offset), Some(130));

        let mut reborn = grid(1, &third);
        reborn.handle.generation = 2;
        let (records, change) = store.update(
            &[reborn, grid(2, &second)],
            &mut voxel_buffer,
            &mut palettes,
        );
        assert!(change.contents);
        assert_eq!(records[0].map(|record| record.voxel_word_offset), Some(0));
        assert_eq!(records[1].map(|record| record.voxel_word_offset), Some(130));
        assert_eq!(voxel_buffer.bytes[0], 3);
        assert_eq!(voxel_buffer.bytes[GRID_BYTES as usize], 2);

        let (records, change) = store.update(&[grid(2, &second)], &mut voxel_buffer, &mut palettes);
        assert!(change.contents);
        assert_eq!(records[0].map(|record| record.voxel_word_offset), Some(130));
        let (_, change) = store.update(&[grid(2, &second)], &mut voxel_buffer, &mut palettes);
        assert!(!change.contents);

        let (records, _) = store.update(&[], &mut voxel_buffer, &mut palettes);
        assert!(records.is_empty());
        assert_eq!(store.voxel_bytes(), 0);
    }

    #[test]
    fn an_opaque_fade_packs_to_zero() {
        assert_eq!(dissolve_of(GridFade::OPAQUE), 0);
        assert_eq!(dissolve_of(GridFade::new(1.0, true)), 0);
        assert_eq!(dissolve_of(GridFade::new(7.0, false)), 0);
        assert_eq!(dissolve_of(GridFade::new(f32::NAN, false)), 0);
        assert_eq!(GridRecord::default().dissolve, 0);
        assert!(GridRecord::default().is_drawn() && GridRecord::default().casts());
    }

    #[test]
    fn a_fade_packs_its_missing_levels_and_flags() {
        assert_eq!(dissolve_of(GridFade::new(0.75, false)), FADE_LEVELS / 4);
        assert_eq!(
            dissolve_of(GridFade::new(0.25, true)),
            (FADE_LEVELS * 3 / 4) | DISSOLVE_COMPLEMENT | DISSOLVE_NO_CAST,
        );
        assert_eq!(
            dissolve_of(GridFade::new(-3.0, false)),
            FADE_LEVELS | DISSOLVE_NO_CAST,
        );
        assert_eq!(dissolve_of(GridFade::new(0.5, false)), FADE_LEVELS / 2);
    }

    #[test]
    fn the_record_carries_the_fade_and_says_what_it_does() {
        let materials = voxels(1);
        let mut faded = grid(1, &materials);
        faded.fade = GridFade::new(0.0, true);
        let record = record_of(&faded, 0, 0);
        assert!(!record.is_drawn() && !record.casts());
        faded.fade = GridFade::new(0.4, false);
        let record = record_of(&faded, 0, 0);
        assert!(record.is_drawn() && !record.casts());
        faded.fade = GridFade::new(0.5, true);
        let record = record_of(&faded, 0, 0);
        assert!(record.is_drawn() && record.casts());
    }

    /// Whether a grid of `dissolve` is drawn on dither level `level`, as
    /// `grid_dissolved` of `frame.wgsl` decides it.
    fn drawn_on(dissolve: u32, level: u32) -> bool {
        let missing = dissolve & DISSOLVE_LEVEL_MASK;
        if dissolve & DISSOLVE_COMPLEMENT != 0 {
            level >= missing
        } else {
            level + missing < FADE_LEVELS
        }
    }

    #[test]
    fn complementary_fades_leave_no_level_uncovered() {
        for step in 0..=1000u32 {
            let amount = step as f32 / 1000.0;
            let incoming = dissolve_of(GridFade::new(amount, false));
            let outgoing = dissolve_of(GridFade::new(1.0 - amount, true));
            let doubled = (0..FADE_LEVELS)
                .filter(|&level| drawn_on(incoming, level) && drawn_on(outgoing, level))
                .count();
            assert!(doubled <= 1, "fade {amount} draws {doubled} levels twice");
            for level in 0..FADE_LEVELS {
                assert!(
                    drawn_on(incoming, level) || drawn_on(outgoing, level),
                    "fade {amount} leaves level {level} to neither grid"
                );
            }
        }
    }

    /// The bytes a grid's slot should hold, worked out a voxel at a time:
    /// the voxels four to a little endian word, then the bit of every brick
    /// of four and every block of sixteen voxels a side that holds a voxel.
    fn reference_bytes(dims: GridDims, materials: &[u8]) -> Vec<u8> {
        let along = |voxels: u32, shift: u32| (voxels + (1 << shift) - 1) >> shift;
        let mut words: Vec<u32> = materials
            .chunks(4)
            .map(|chunk| {
                chunk
                    .iter()
                    .enumerate()
                    .fold(0, |word, (byte, &id)| word | u32::from(id) << (8 * byte))
            })
            .collect();
        for shift in [2, 4] {
            let (wide, high, deep) = (
                along(dims.x, shift),
                along(dims.y, shift),
                along(dims.z, shift),
            );
            let mut level = vec![0u32; (wide * high * deep).div_ceil(32) as usize];
            for (index, &id) in materials.iter().enumerate() {
                let index = index as u32;
                let (x, y, z) = (
                    index % dims.x,
                    index / dims.x % dims.y,
                    index / dims.x / dims.y,
                );
                if id != 0 {
                    let bit = ((z >> shift) * high + (y >> shift)) * wide + (x >> shift);
                    level[(bit / 32) as usize] |= 1 << (bit % 32);
                }
            }
            words.extend(level);
        }
        bytemuck::cast_slice(&words).to_vec()
    }

    /// A grid's slot holds the same bytes whether the renderer builds the
    /// occupancy or is handed it, for a grid whose sides are no multiple of a
    /// word, a brick or a block, and a wrong count of handed words is ignored.
    #[test]
    fn writes_the_same_bytes_with_and_without_prebuilt_occupancy() {
        let dims = GridDims { x: 19, y: 7, z: 21 };
        let materials: Vec<u8> = (0..dims.x * dims.y * dims.z)
            .map(|index| {
                let scrambled = index.wrapping_mul(0x9E37_79B1) >> 24;
                if index % 97 < 60 || scrambled < 200 {
                    0
                } else {
                    scrambled as u8
                }
            })
            .collect();
        let expected = reference_bytes(dims, &materials);
        let prebuilt = crate::frame::grid_occupancy(dims, &materials);
        let short = &prebuilt[1..];
        for occupancy in [None, Some(prebuilt.as_slice()), Some(short)] {
            let mut described = grid(1, &materials);
            described.dims = dims;
            described.occupancy = occupancy;
            let mut store = GridStore::default();
            let mut voxel_buffer = Memory::new(1 << 20);
            let mut palettes = Memory::new(PALETTE_BYTES);
            let (records, _) = store.update(&[described], &mut voxel_buffer, &mut palettes);
            assert!(records[0].is_some());
            assert_eq!(voxel_buffer.bytes, expected);
        }
    }

    /// A large grid whose owner names the boxes that changed has only those
    /// written, and the buffer then holds the bytes a whole write gives:
    /// whatever the boxes clear or fill, wherever they lie, and whether or
    /// not the last word of the grid is a whole one. Boxes for another
    /// version than the one the buffer holds are not trusted.
    #[test]
    fn changed_boxes_are_written_alone_and_give_the_same_bytes() {
        let dims = GridDims {
            x: 50,
            y: 37,
            z: 43,
        };
        let count = (dims.x * dims.y * dims.z) as usize;
        assert!(count >= super::PATCH_MIN_VOXELS && !count.is_multiple_of(4));
        let mut materials = vec![7u8; count];
        let mut store = GridStore::default();
        let mut voxel_buffer = Memory::new(1 << 20);
        let mut palettes = Memory::new(PALETTE_BYTES);
        /// The grid of the test over `materials` at a content version.
        fn described(materials: &[u8], dims: GridDims, version: u64) -> Grid<'_> {
            let mut described = grid(1, materials);
            described.dims = dims;
            described.version = version;
            described
        }
        store.update(
            &[described(&materials, dims, 1)],
            &mut voxel_buffer,
            &mut palettes,
        );
        assert_eq!(voxel_buffer.bytes, reference_bytes(dims, &materials));

        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = |limit: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % u64::from(limit)) as u32
        };
        for version in 2..60u64 {
            let extent = [dims.x, dims.y, dims.z];
            let mut boxes = Vec::new();
            for _ in 0..1 + next(3) {
                let mut cells = super::VoxelBox {
                    min: [0; 3],
                    max: [0; 3],
                };
                for axis in 0..3 {
                    cells.min[axis] = next(extent[axis]);
                    cells.max[axis] = (cells.min[axis] + next(9)).min(extent[axis] - 1);
                }
                let fill = [0, 0, 9][next(3) as usize];
                for z in cells.min[2]..=cells.max[2] {
                    for y in cells.min[1]..=cells.max[1] {
                        for x in cells.min[0]..=cells.max[0] {
                            materials[(x + dims.x * (y + dims.y * z)) as usize] = fill;
                        }
                    }
                }
                boxes.push(cells);
            }
            if version % 7 == 0 {
                boxes.push(super::VoxelBox {
                    min: [dims.x - 1, dims.y - 1, dims.z - 1],
                    max: [dims.x + 5, dims.y, dims.z],
                });
                materials[count - 1] = 3;
            }
            let mut changed = described(&materials, dims, version);
            changed.changed = &boxes;
            changed.changed_since = version - 1;
            let before = voxel_buffer.written;
            store.update(&[changed], &mut voxel_buffer, &mut palettes);
            assert!(
                voxel_buffer.written - before < count / 2,
                "version {version} wrote the whole grid"
            );
            assert_eq!(
                voxel_buffer.bytes,
                reference_bytes(dims, &materials),
                "version {version}"
            );
        }

        let stale = [super::VoxelBox {
            min: [0; 3],
            max: [0; 3],
        }];
        materials.fill(0);
        let mut untrusted = described(&materials, dims, 100);
        untrusted.changed = &stale;
        untrusted.changed_since = 1;
        store.update(&[untrusted], &mut voxel_buffer, &mut palettes);
        assert_eq!(voxel_buffer.bytes, reference_bytes(dims, &materials));
    }

    /// The packed rows of a grid, put into a buffer that holds the grid as
    /// it was, give the grid as it is, and no word is named twice.
    #[test]
    fn packed_rows_give_the_words_of_the_grid() {
        let dims = GridDims {
            x: 50,
            y: 37,
            z: 43,
        };
        let count = (dims.x * dims.y * dims.z) as usize;
        assert!(!count.is_multiple_of(4));
        /// The words the voxels take, the last padded with empty voxels.
        fn words_of(materials: &[u8]) -> Vec<u32> {
            materials
                .chunks(4)
                .map(|voxels| {
                    let mut word = [0u8; 4];
                    word[..voxels.len()].copy_from_slice(voxels);
                    u32::from_le_bytes(word)
                })
                .collect()
        }
        let before = vec![7u8; count];
        let mut materials = before.clone();
        let boxes = [
            super::VoxelBox {
                min: [10, 2, 3],
                max: [30, 35, 40],
            },
            super::VoxelBox {
                min: [25, 30, 38],
                max: [49, 36, 42],
            },
        ];
        for cells in &boxes {
            for z in cells.min[2]..=cells.max[2] {
                for y in cells.min[1]..=cells.max[1] {
                    for x in cells.min[0]..=cells.max[0] {
                        materials[(x + dims.x * (y + dims.y * z)) as usize] = (x % 5) as u8;
                    }
                }
            }
        }
        let mut changed = grid(1, &materials);
        changed.dims = dims;
        changed.changed = &boxes;
        let mut packed = super::Packed::default();
        assert!(super::pack_rows(&changed, 5, &mut packed));
        let mut buffer = vec![0u32; 5];
        buffer.extend(words_of(&before));
        let mut named = vec![false; buffer.len()];
        for stretch in &packed.stretches {
            for word in 0..stretch[2] as usize {
                let to = stretch[0] as usize + word;
                assert!(!std::mem::replace(&mut named[to], true), "word {to} twice");
                buffer[to] = packed.words[stretch[1] as usize + word];
            }
        }
        assert_eq!(buffer[5..], words_of(&materials));
        assert!(packed.words.len() < count / 8);

        let few = [super::VoxelBox {
            min: [1, 1, 1],
            max: [3, 3, 3],
        }];
        changed.changed = &few;
        assert!(!super::pack_rows(&changed, 5, &mut packed));
    }
}
