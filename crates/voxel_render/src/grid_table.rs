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

/// Occupancy bits remembered for a grid until its voxels change.
struct CachedOccupancy {
    /// The content version the bits were built for.
    version: u64,
    /// The bits.
    words: Vec<u32>,
    /// Whether any voxel of the grid transmits light.
    transmissive: bool,
}

/// The voxels, occupancy and palettes of a set of grids, packed for upload.
#[derive(Default)]
pub struct Packed {
    /// The voxels and occupancy of every grid, back to back.
    pub voxel_words: Vec<u32>,
    /// The palette entries of every grid, 256 each.
    pub palettes: Vec<PaletteEntry>,
    /// Indices of the grids with a voxel that transmits light.
    pub transmissive: Vec<u32>,
}

/// The records of `grids`: their poses and where their data will sit once packed.
pub fn records(grids: &[Grid<'_>]) -> Vec<GridRecord> {
    let mut voxel_offset = 0;
    let mut palette_offset = 0;
    grids
        .iter()
        .map(|grid| {
            let record = record_of(grid, voxel_offset, palette_offset);
            voxel_offset += grid_words(grid);
            palette_offset += PALETTE_SIZE as u32;
            record
        })
        .collect()
}

/// Remembers the occupancy of grids between frames, so a grid is scanned only
/// when its voxels change.
#[derive(Default)]
pub struct OccupancyCache {
    /// Occupancy by grid.
    entries: HashMap<GridHandle, CachedOccupancy>,
}

impl OccupancyCache {
    /// The occupancy of `draw` and whether it transmits light, scanned when the grid's content changed.
    fn scan(&mut self, grid: &Grid<'_>) -> (&[u32], bool) {
        let version = grid.version;
        let words = occupancy_words(grid.dims) as usize;
        let entry = self
            .entries
            .entry(grid.handle)
            .or_insert_with(|| CachedOccupancy {
                version: 0,
                words: Vec::new(),
                transmissive: false,
            });
        if entry.version != version || entry.words.len() != words {
            entry.words = build_occupancy(grid);
            entry.transmissive = transmits(grid);
            entry.version = version;
        }
        (&entry.words, entry.transmissive)
    }

    /// Forgets grids that no longer draw, once the cache holds more than
    /// twice the frame's grids and sixteen more.
    fn prune(&mut self, grids: &[Grid<'_>]) {
        if self.entries.len() <= grids.len() * 2 + 16 {
            return;
        }
        self.entries
            .retain(|handle, _| grids.iter().any(|grid| grid.handle == *handle));
    }

    /// Packs the voxels, occupancy and palettes of `grids`.
    pub fn pack(&mut self, grids: &[Grid<'_>]) -> Packed {
        let mut packed = Packed::default();
        for (index, grid) in grids.iter().enumerate() {
            pack_voxels(grid, &mut packed.voxel_words);
            let (occupancy, transmissive) = self.scan(grid);
            packed.voxel_words.extend_from_slice(occupancy);
            let palette = grid.palette.iter().take(PALETTE_SIZE).map(PaletteEntry::of);
            let filled = packed.palettes.len() + PALETTE_SIZE;
            packed.palettes.extend(palette);
            packed
                .palettes
                .resize(filled, PaletteEntry::default_entry());
            if transmissive {
                packed.transmissive.push(index as u32);
            }
        }
        self.prune(grids);
        packed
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

/// Whether any voxel of the grid lets light through.
fn transmits(grid: &Grid<'_>) -> bool {
    grid.materials.iter().any(|&material| {
        material != 0
            && grid
                .palette
                .get(usize::from(material))
                .is_some_and(|entry| entry.transmission > 0.0)
    })
}
