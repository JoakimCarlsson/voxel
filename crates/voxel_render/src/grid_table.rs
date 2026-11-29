//! The grid table: where each grid's voxels and palette live in the shared
//! buffers, its pose, and the occupancy hierarchy that lets rays skip empty
//! space.

use std::collections::HashMap;

use voxel_math::{Vec3, select_clamp, select_max};

use crate::frame::{
    Grid, GridDims, GridFade, GridHandle, Material, PALETTE_SIZE, VOXEL_SIZE_METERS,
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

    /// Bytes of the voxel buffer in use: up to the end of the last slot, the
    /// free ranges before it included.
    pub fn voxel_bytes(&self) -> u64 {
        u64::from(self.voxel_end) * 4
    }

    /// Gives a grid of `len` words a slot holding `version`, reusing the
    /// palette of the slot it had. Returns false, leaving the grid without a
    /// slot, when a buffer has no room within its limit.
    fn place(&mut self, handle: GridHandle, len: u32, version: u64, limits: (u32, u32)) -> bool {
        let old = self.slots.remove(&handle);
        if let Some(slot) = old {
            self.free_voxels(slot.voxel_offset, slot.voxel_len);
        }
        let Some(voxel_offset) = self.allocate_voxels(len, limits.0) else {
            if let Some(slot) = old {
                self.free_palettes.push(slot.palette);
            }
            return false;
        };
        let kept = old.map(|slot| slot.palette);
        let Some(palette) = kept.or_else(|| self.allocate_palette(limits.1)) else {
            self.free_voxels(voxel_offset, len);
            return false;
        };
        self.slots.insert(
            handle,
            Slot {
                voxel_offset,
                voxel_len: len,
                palette,
                version,
            },
        );
        true
    }

    /// Brings the buffers up to date with `grids` and returns their records,
    /// in the order of `grids`. A grid that fits neither a free range nor the
    /// room left below a buffer's limit has no record: it holds no slot, is
    /// counted in the change, and is tried again by the next update. Nothing
    /// is reserved or written past a buffer's limit.
    pub fn update(
        &mut self,
        grids: &[Grid<'_>],
        voxels: &mut impl StoreBuffer,
        palettes: &mut impl StoreBuffer,
    ) -> (Vec<Option<GridRecord>>, StoreChange) {
        let limits = (
            voxel_word_limit(voxels.limit_bytes()),
            palette_limit(palettes.limit_bytes()),
        );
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
                    change.contents |= existing.is_some();
                    if self.place(grid.handle, len, grid.version, limits) {
                        dirty.push(index);
                    } else {
                        change.refused += 1;
                        change.refused_bytes += u64::from(len) * 4;
                    }
                }
            }
        }

        let voxel_bytes = self.voxel_bytes();
        let palette_bytes = u64::from(self.palette_end) * PALETTE_BYTES;
        let grew_voxels = voxels.reserve_bytes(voxel_bytes);
        let grew_palettes = palettes.reserve_bytes(palette_bytes);
        change.replaced = grew_voxels || grew_palettes;
        change.contents |= !dirty.is_empty();

        let mut words = Vec::new();
        for index in dirty {
            let grid = &grids[index];
            let Some(slot) = self.slots.get(&grid.handle).copied() else {
                continue;
            };
            let offset = u64::from(slot.voxel_offset) * 4;
            write_voxels(grid.materials, offset, voxels, &mut words);
            let built;
            let occupancy = match grid.occupancy {
                Some(prebuilt) if prebuilt.len() == occupancy_words(grid.dims) as usize => prebuilt,
                _ => {
                    built = build_occupancy(grid.dims, grid.materials);
                    &built
                }
            };
            voxels.write_bytes(
                offset + u64::from(voxel_words(grid)) * 4,
                bytemuck::cast_slice(occupancy),
            );
            let mut entries: Vec<PaletteEntry> = grid
                .palette
                .iter()
                .take(PALETTE_SIZE)
                .map(PaletteEntry::of)
                .collect();
            entries.resize(PALETTE_SIZE, PaletteEntry::default_entry());
            palettes.write_bytes(
                u64::from(slot.palette) * PALETTE_BYTES,
                bytemuck::cast_slice(&entries),
            );
        }

        let records = grids
            .iter()
            .map(|grid| {
                self.slots.get(&grid.handle).map(|slot| {
                    record_of(grid, slot.voxel_offset, slot.palette * PALETTE_SIZE as u32)
                })
            })
            .collect();
        (records, change)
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
    use crate::frame::{Grid, GridDims, GridFade, GridHandle};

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
    }

    impl Memory {
        /// An empty buffer of at most `limit` bytes.
        fn new(limit: u64) -> Self {
            Self {
                bytes: Vec::new(),
                limit,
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
        let mut store = GridStore::default();
        let mut voxel_buffer = Memory::new(GRID_BYTES * 8);
        let mut palettes = Memory::new(PALETTE_BYTES);
        let both = [grid(1, &first), grid(2, &second)];
        let (records, change) = store.update(&both, &mut voxel_buffer, &mut palettes);
        assert!(records[0].is_some() && records[1].is_none());
        assert_eq!(change.refused, 1);
        assert_eq!(store.voxel_bytes(), GRID_BYTES);

        let (records, change) = store.update(&[grid(2, &second)], &mut voxel_buffer, &mut palettes);
        assert!(records[0].is_some());
        assert_eq!(change.refused, 0);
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
}
