//! The grid table: where each grid's voxels and palette live in the shared
//! buffers, its pose, and the occupancy hierarchy that lets rays skip empty
//! space.

use std::collections::HashMap;

use voxel_math::{Vec3, select_clamp, select_max};

use crate::frame::{Grid, GridDims, GridHandle, Material, PALETTE_SIZE, VOXEL_SIZE_METERS};

/// Voxels per side of an occupancy brick, as a shift.
const BRICK_SHIFT: u32 = 2;

/// Voxels per side of an occupancy block, as a shift.
const BLOCK_SHIFT: u32 = 4;

/// A grid's place in the buffers and its pose.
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

/// Builds the brick and block occupancy bits of a grid.
pub fn build_occupancy(grid: &Grid<'_>) -> Vec<u32> {
    let dims = grid.dims;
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
            let Some(row) = grid.materials.get(row_start..row_start + dims.x as usize) else {
                continue;
            };
            let brick_row =
                (u64::from(z >> BRICK_SHIFT) * brick_y + u64::from(y >> BRICK_SHIFT)) * brick_x;
            let block_row =
                (u64::from(z >> BLOCK_SHIFT) * block_y + u64::from(y >> BLOCK_SHIFT)) * block_x;
            for (x, &material) in row.iter().enumerate() {
                if material != 0 {
                    set_bit(bricks, brick_row + (x as u64 >> BRICK_SHIFT));
                    set_bit(blocks, block_row + (x as u64 >> BLOCK_SHIFT));
                }
            }
        }
    }
    words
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
    /// Word offset of the grid's voxels and occupancy.
    voxel_offset: u32,
    /// Words the grid's voxels and occupancy take.
    voxel_len: u32,
    /// Index of the grid's palette, in palettes.
    palette: u32,
    /// The content version the buffers hold.
    version: u64,
}

/// The voxel and palette buffers of every grid, kept resident between frames:
/// each grid owns a slot that is written only when the grid appears or its
/// contents change, and returned to a free list when the grid goes away, so
/// streaming grids in and out costs only the grids that moved.
#[derive(Default)]
pub struct GridStore {
    /// Slots by grid.
    slots: HashMap<GridHandle, Slot>,
    /// Free voxel ranges as `(offset, len)` in words, sorted by offset.
    free_voxels: Vec<(u32, u32)>,
    /// Free palette indices.
    free_palettes: Vec<u32>,
    /// Words in use or freed below this mark.
    voxel_end: u32,
    /// Palettes in use or freed below this mark.
    palette_end: u32,
}

/// What a store update did to the buffers.
#[derive(Clone, Copy, Debug, Default)]
pub struct StoreChange {
    /// Whether any grid's slot or contents changed.
    pub contents: bool,
    /// Whether a buffer was replaced, so bind groups must be rebuilt.
    pub replaced: bool,
}

/// Buffers the store writes into.
pub trait StoreBuffer {
    /// Grows the buffer to hold `bytes`, discarding its contents. Returns
    /// whether it was replaced.
    fn reserve_bytes(&mut self, bytes: u64) -> bool;
    /// Writes `bytes` at byte `offset`.
    fn write_bytes(&mut self, offset: u64, bytes: &[u8]);
}

impl GridStore {
    /// Takes `len` words from the free list, or from the end.
    fn allocate_voxels(&mut self, len: u32) -> u32 {
        if let Some(index) = self.free_voxels.iter().position(|&(_, free)| free >= len) {
            let (offset, free) = self.free_voxels[index];
            if free == len {
                self.free_voxels.remove(index);
            } else {
                self.free_voxels[index] = (offset + len, free - len);
            }
            return offset;
        }
        let offset = self.voxel_end;
        self.voxel_end += len;
        offset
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

    /// Takes a palette index from the free list, or from the end.
    fn allocate_palette(&mut self) -> u32 {
        self.free_palettes.pop().unwrap_or_else(|| {
            self.palette_end += 1;
            self.palette_end - 1
        })
    }

    /// Brings the buffers up to date with `grids` and returns their records,
    /// in the order of `grids`.
    pub fn update(
        &mut self,
        grids: &[Grid<'_>],
        voxels: &mut impl StoreBuffer,
        palettes: &mut impl StoreBuffer,
    ) -> (Vec<GridRecord>, StoreChange) {
        let mut change = StoreChange::default();
        let live: std::collections::HashSet<GridHandle> =
            grids.iter().map(|grid| grid.handle).collect();
        let gone: Vec<GridHandle> = self
            .slots
            .keys()
            .copied()
            .filter(|handle| !live.contains(handle))
            .collect();
        for handle in gone {
            if let Some(slot) = self.slots.remove(&handle) {
                self.free_voxels(slot.voxel_offset, slot.voxel_len);
                self.free_palettes.push(slot.palette);
                change.contents = true;
            }
        }

        let mut dirty = Vec::new();
        for (index, grid) in grids.iter().enumerate() {
            let len = grid_words(grid);
            match self.slots.get_mut(&grid.handle) {
                Some(slot) if slot.voxel_len == len => {
                    if slot.version != grid.version {
                        slot.version = grid.version;
                        dirty.push(index);
                    }
                }
                existing => {
                    let old = existing.map(|slot| *slot);
                    let palette = match old {
                        Some(slot) => {
                            self.free_voxels(slot.voxel_offset, slot.voxel_len);
                            slot.palette
                        }
                        None => self.allocate_palette(),
                    };
                    let voxel_offset = self.allocate_voxels(len);
                    self.slots.insert(
                        grid.handle,
                        Slot {
                            voxel_offset,
                            voxel_len: len,
                            palette,
                            version: grid.version,
                        },
                    );
                    dirty.push(index);
                }
            }
        }

        let voxel_bytes = u64::from(self.voxel_end) * 4;
        let palette_bytes = u64::from(self.palette_end)
            * PALETTE_SIZE as u64
            * std::mem::size_of::<PaletteEntry>() as u64;
        let grew_voxels = voxels.reserve_bytes(voxel_bytes);
        let grew_palettes = palettes.reserve_bytes(palette_bytes);
        change.replaced = grew_voxels || grew_palettes;
        if change.replaced {
            dirty = (0..grids.len()).collect();
        }
        change.contents |= !dirty.is_empty();

        let mut words = Vec::new();
        for index in dirty {
            let grid = &grids[index];
            let Some(slot) = self.slots.get(&grid.handle).copied() else {
                continue;
            };
            words.clear();
            pack_voxels(grid, &mut words);
            words.extend(build_occupancy(grid));
            voxels.write_bytes(
                u64::from(slot.voxel_offset) * 4,
                bytemuck::cast_slice(&words),
            );
            let mut entries: Vec<PaletteEntry> = grid
                .palette
                .iter()
                .take(PALETTE_SIZE)
                .map(PaletteEntry::of)
                .collect();
            entries.resize(PALETTE_SIZE, PaletteEntry::default_entry());
            palettes.write_bytes(
                u64::from(slot.palette)
                    * PALETTE_SIZE as u64
                    * std::mem::size_of::<PaletteEntry>() as u64,
                bytemuck::cast_slice(&entries),
            );
        }

        let records = grids
            .iter()
            .map(|grid| {
                let slot = self.slots[&grid.handle];
                record_of(grid, slot.voxel_offset, slot.palette * PALETTE_SIZE as u32)
            })
            .collect();
        (records, change)
    }
}

/// Appends the voxels of a grid, four to a little endian word.
fn pack_voxels(grid: &Grid<'_>, words: &mut Vec<u32>) {
    words.extend(grid.materials.chunks(4).map(|chunk| {
        let mut bytes = [0u8; 4];
        bytes[..chunk.len()].copy_from_slice(chunk);
        u32::from_le_bytes(bytes)
    }));
}
