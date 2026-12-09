//! Voxel collision data: one byte per cell holding a solid bit and the six
//! faces that touch empty space, so only the shell of a body takes part in
//! collision.
//!
//! The cell `(x, y, z)` lies between `(x, y, z) * size` and
//! `(x + 1, y + 1, z + 1) * size` in the grid's own space. A shape that holds
//! voxels places that space with the transform of its [`crate::shape::Cuboid`],
//! whose box is the extent of the grid, so its centre is the middle of the
//! grid.

use std::sync::{Mutex, OnceLock, PoisonError};

use crate::material::Material;
use voxel_math::{Basis, Vec3, floor_to_i32};

/// Bit of a cell that is set while the cell is solid.
pub const SOLID: u8 = 0x80;

/// Bits of a cell that say which faces touch empty space, in the order -x, +x,
/// -y, +y, -z, +z.
pub const OPEN_FACES: u8 = 0x3F;

/// Number of palette entries a voxel shape holds materials for.
pub const PALETTE_SIZE: usize = 256;

/// Mass, centre of mass and inertia of a voxel shape in its own space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VoxelMass {
    /// Total mass in kilograms.
    pub mass: f32,
    /// Centre of mass in the grid's space, from the middle of the grid.
    pub center: Vec3,
    /// Inertia tensor about the centre of mass.
    pub inertia: Basis,
}

/// A job that is run once for every index below a count, on any thread: one
/// part of a copy that [`VoxelCollision::copy_with`] deals out.
pub type Part<'a> = dyn Fn(usize) + Sync + 'a;

/// The collision data of a voxel grid: which cells are solid, which of their
/// faces are open, and the material of each cell.
#[derive(Clone, Debug, PartialEq)]
pub struct VoxelCollision {
    /// Cells along each axis.
    dims: [u32; 3],
    /// Edge length of a cell in metres.
    size: f32,
    /// Solid bit and open-face bits of each cell, x fastest, then y, then z.
    flags: Vec<u8>,
    /// Palette id of each cell.
    ids: Vec<u8>,
    /// Inclusive surface-cell bounds of each x row; empty rows have reversed bounds.
    surface_rows: Vec<[i32; 2]>,
    /// Physics material of each palette id.
    materials: Vec<Material>,
    /// Number of solid cells.
    solid_count: u32,
    /// The palette id of every cell when all are solid and share one, which
    /// makes the grid a plain box. Chipping a cell clears it for good.
    uniform: Option<u8>,
    /// Mass properties of the solid cells, summed the first time they are
    /// asked for: a static body never needs them.
    mass: OnceLock<VoxelMass>,
    /// One bit per block of [`BLOCK_CELLS`] cells along each axis, x fastest,
    /// then y, then z: whether any cell of the block has an open face. A
    /// scan asks it whether a stretch of the grid holds any surface at all
    /// before it reads a row of it.
    surface_blocks: Vec<u64>,
}

/// Cells along each axis of a block of the surface map, as a power of two.
const BLOCK_SHIFT: u32 = 2;

/// Cells along each axis of a block of the surface map.
const BLOCK_CELLS: usize = 1 << BLOCK_SHIFT;

/// Most blocks [`VoxelCollision::surface_within`] looks at before it answers
/// that there may be a surface without looking.
const MAX_BLOCKS_ASKED: usize = 512;

/// Returns the number of blocks of the surface map along an axis of `cells`
/// cells.
const fn blocks_along(cells: usize) -> usize {
    cells.div_ceil(BLOCK_CELLS)
}

/// Returns the index of a cell in a grid of `dims`.
const fn index_of(dims: [u32; 3], x: u32, y: u32, z: u32) -> usize {
    x as usize + dims[0] as usize * (y as usize + dims[1] as usize * z as usize)
}

/// Returns the first physical palette id when every id from it on is
/// physical and none below it is, which is how the bands of a palette are
/// laid out. The cells of such a palette are told solid from empty by one
/// comparison, which the compiler turns into a pass over many cells at once.
fn solid_threshold(physical: &[bool; PALETTE_SIZE]) -> Option<u8> {
    let first = physical.iter().position(|&solid| solid)?;
    physical[first..]
        .iter()
        .all(|&solid| solid)
        .then_some(first as u8)
}

impl VoxelCollision {
    /// Builds the collision data of a grid of palette ids, x fastest, then y,
    /// then z. A cell is solid when its id is physical and every missing
    /// palette entry takes the default material. Mass properties use each
    /// cell's density, the cell as a solid cube.
    ///
    /// # Panics
    ///
    /// When `ids` does not hold one id per cell.
    pub fn new(
        dims: [u32; 3],
        size: f32,
        ids: Vec<u8>,
        physical: &[bool; PALETTE_SIZE],
        materials: &[Material],
    ) -> Self {
        let count = dims[0] as usize * dims[1] as usize * dims[2] as usize;
        assert_eq!(ids.len(), count, "one id per cell");
        let used = ids
            .iter()
            .copied()
            .max()
            .map_or(1, |id| usize::from(id) + 1);
        let mut table = materials[..used.min(materials.len())].to_vec();
        table.resize(used, Material::default());
        let flags: Vec<u8> = match solid_threshold(physical) {
            Some(first) => ids
                .iter()
                .map(|&id| if id >= first { SOLID } else { 0 })
                .collect(),
            None => ids
                .iter()
                .map(|&id| if physical[usize::from(id)] { SOLID } else { 0 })
                .collect(),
        };
        let solid_count = flags.iter().filter(|&&flag| flag != 0).count() as u32;
        let uniform = (solid_count as usize == count)
            .then(|| ids.first().copied())
            .flatten()
            .filter(|&first| ids.iter().all(|&id| id == first));
        let blocks = blocks_along(dims[0] as usize)
            * blocks_along(dims[1] as usize)
            * blocks_along(dims[2] as usize);
        let mut collision = Self {
            dims,
            size,
            flags,
            ids,
            surface_rows: vec![[1, 0]; dims[1] as usize * dims[2] as usize],
            materials: table,
            solid_count,
            uniform,
            mass: OnceLock::new(),
            surface_blocks: vec![0; blocks.div_ceil(64)],
        };
        collision.mark_open_faces();
        if count != 0 {
            let last = dims.map(|cells| cells as usize - 1);
            collision.mark_blocks([0, 0, 0], last);
        }
        collision
    }

    /// Returns the number of cells along each axis.
    pub const fn dims(&self) -> [u32; 3] {
        self.dims
    }

    /// Returns the edge length of a cell in metres.
    pub const fn size(&self) -> f32 {
        self.size
    }

    /// Returns half the extent of the grid along each axis.
    pub fn half_extents(&self) -> Vec3 {
        Vec3::new(
            self.dims[0] as f32 * self.size * 0.5,
            self.dims[1] as f32 * self.size * 0.5,
            self.dims[2] as f32 * self.size * 0.5,
        )
    }

    /// Returns the number of solid cells.
    pub const fn solid_count(&self) -> u32 {
        self.solid_count
    }

    /// Returns the material of the grid when every cell is solid and has the
    /// same palette id: the grid is then exactly its box and collides as one.
    pub fn solid_box_material(&self) -> Option<&Material> {
        self.uniform.map(|id| &self.materials[usize::from(id)])
    }

    /// Returns the mass properties of the solid cells, summing them on the
    /// first call.
    pub fn mass(&self) -> &VoxelMass {
        self.mass.get_or_init(|| self.compute_mass())
    }

    /// Tells whether two hold the same cells: the same extent and cell size,
    /// the same palette id, solid bit and open faces in every cell, and the
    /// same surface rows and count of solid cells. The material tables are
    /// not compared; a table may hold entries no cell uses.
    pub fn same_cells(&self, other: &Self) -> bool {
        self.dims == other.dims
            && self.size == other.size
            && self.flags == other.flags
            && self.ids == other.ids
            && self.surface_rows == other.surface_rows
            && self.solid_count == other.solid_count
    }

    /// Returns the flag byte of a cell, zero outside the grid.
    pub fn flags_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if x < 0
            || y < 0
            || z < 0
            || x as u32 >= self.dims[0]
            || y as u32 >= self.dims[1]
            || z as u32 >= self.dims[2]
        {
            return 0;
        }
        self.flags[index_of(self.dims, x as u32, y as u32, z as u32)]
    }

    /// Returns the flag bytes of a valid row, indexed by x.
    pub(crate) fn row_flags(&self, y: i32, z: i32) -> &[u8] {
        let start = index_of(self.dims, 0, y as u32, z as u32);
        &self.flags[start..start + self.dims[0] as usize]
    }

    /// Returns the surface-cell range of a valid row clipped to inclusive x bounds.
    pub(crate) fn surface_range(
        &self,
        y: i32,
        z: i32,
        low: i32,
        high: i32,
    ) -> std::ops::RangeInclusive<i32> {
        let [first, last] = self.surface_rows[y as usize + self.dims[1] as usize * z as usize];
        low.max(first)..=high.min(last)
    }

    /// Tells whether any cell from `low` through `high`, both inside the
    /// grid, may have an open face. A no is certain; a yes is not, since the
    /// answer is read from blocks of cells, and a stretch of very many
    /// blocks is not looked at.
    pub(crate) fn surface_within(&self, low: [i32; 3], high: [i32; 3]) -> bool {
        let first = low.map(|cell| cell as usize >> BLOCK_SHIFT);
        let last = high.map(|cell| cell as usize >> BLOCK_SHIFT);
        let asked = (last[0] - first[0] + 1) * (last[1] - first[1] + 1) * (last[2] - first[2] + 1);
        if asked > MAX_BLOCKS_ASKED {
            return true;
        }
        let across = blocks_along(self.dims[0] as usize);
        let up = blocks_along(self.dims[1] as usize);
        (first[2]..=last[2]).any(|z| {
            (first[1]..=last[1]).any(|y| {
                let row = across * (y + up * z);
                (row + first[0]..=row + last[0])
                    .any(|bit| self.surface_blocks[bit >> 6] & (1 << (bit & 63)) != 0)
            })
        })
    }

    /// Works the blocks of the surface map that hold the cells from `low`
    /// through `high`, both inside the grid, out again from the open faces of
    /// their cells.
    fn mark_blocks(&mut self, low: [usize; 3], high: [usize; 3]) {
        let [nx, ny, nz] = self.dims.map(|cells| cells as usize);
        let across = blocks_along(nx);
        let up = blocks_along(ny);
        let first = low.map(|cell| cell >> BLOCK_SHIFT);
        let last = high.map(|cell| cell >> BLOCK_SHIFT);
        for z in first[2]..=last[2] {
            for y in first[1]..=last[1] {
                let row = across * (y + up * z);
                for bit in row + first[0]..=row + last[0] {
                    self.surface_blocks[bit >> 6] &= !(1 << (bit & 63));
                }
            }
        }
        let from = first.map(|block| block << BLOCK_SHIFT);
        let to = [
            (((last[0] + 1) << BLOCK_SHIFT) - 1).min(nx - 1),
            (((last[1] + 1) << BLOCK_SHIFT) - 1).min(ny - 1),
            (((last[2] + 1) << BLOCK_SHIFT) - 1).min(nz - 1),
        ];
        for z in from[2]..=to[2] {
            for y in from[1]..=to[1] {
                let [open_first, open_last] = self.surface_rows[y + ny * z];
                let start = from[0].max(open_first.max(0) as usize);
                let end = (to[0] as i32).min(open_last);
                if end < start as i32 {
                    continue;
                }
                let cells = nx * (y + ny * z);
                let row = across * ((y >> BLOCK_SHIFT) + up * (z >> BLOCK_SHIFT));
                let open = &self.flags[cells + start..=cells + end as usize];
                let lead = (BLOCK_CELLS - start % BLOCK_CELLS).min(open.len());
                let (head, rest) = open.split_at(lead);
                let pieces = std::iter::once(head).chain(rest.chunks(BLOCK_CELLS));
                for (piece, block) in pieces.zip(start >> BLOCK_SHIFT..) {
                    if piece.iter().fold(0, |any, flag| any | flag) & OPEN_FACES != 0 {
                        let bit = row + block;
                        self.surface_blocks[bit >> 6] |= 1 << (bit & 63);
                    }
                }
            }
        }
    }

    /// Returns the physics material of a cell, the default outside the grid.
    pub fn material_at(&self, x: i32, y: i32, z: i32) -> &Material {
        if x < 0
            || y < 0
            || z < 0
            || x as u32 >= self.dims[0]
            || y as u32 >= self.dims[1]
            || z as u32 >= self.dims[2]
        {
            return &self.materials[0];
        }
        let id = self.ids[index_of(self.dims, x as u32, y as u32, z as u32)];
        &self.materials[usize::from(id)]
    }

    /// Returns the centre of a cell relative to the middle of the grid.
    pub fn cell_center(&self, x: i32, y: i32, z: i32) -> Vec3 {
        let half = self.half_extents();
        Vec3::new(
            (x as f32 + 0.5) * self.size - half.x,
            (y as f32 + 0.5) * self.size - half.y,
            (z as f32 + 0.5) * self.size - half.z,
        )
    }

    /// Returns the cell that contains a point given relative to the middle of
    /// the grid, which may lie outside the grid.
    pub fn cell_of(&self, point: Vec3) -> [i32; 3] {
        let half = self.half_extents();
        let inverse = 1.0 / self.size;
        [
            floor_to_i32((point.x + half.x) * inverse),
            floor_to_i32((point.y + half.y) * inverse),
            floor_to_i32((point.z + half.z) * inverse),
        ]
    }

    /// Sets the open-face bits of every solid cell: a face is open when the
    /// neighbour across it is not solid or lies outside the grid.
    ///
    /// Rows are sorted first into empty, full and mixed. An empty row has
    /// nothing to mark, and a full row between four full rows is open only at
    /// its two ends, so the inside of a solid body costs a row, not a cell.
    fn mark_open_faces(&mut self) {
        /// A row with no solid cell.
        const EMPTY: u8 = 0;
        /// A row of solid cells only.
        const FULL: u8 = 1;
        /// A row with both.
        const MIXED: u8 = 2;
        let [nx, ny, nz] = self.dims.map(|n| n as usize);
        if nx == 0 {
            return;
        }
        let stride_y = nx;
        let stride_z = nx * ny;
        let rows: Vec<u8> = self
            .flags
            .chunks_exact(nx)
            .map(|row| {
                let solid = row.iter().filter(|flag| **flag & SOLID != 0).count();
                if solid == 0 {
                    EMPTY
                } else if solid == nx {
                    FULL
                } else {
                    MIXED
                }
            })
            .collect();

        for z in 0..nz {
            for y in 0..ny {
                let slot = y + ny * z;
                let row = y * stride_y + z * stride_z;
                if rows[slot] == EMPTY {
                    self.surface_rows[slot] = [nx as i32, -1];
                    continue;
                }
                let enclosed = rows[slot] == FULL
                    && y > 0
                    && y + 1 < ny
                    && z > 0
                    && z + 1 < nz
                    && rows[slot - 1] == FULL
                    && rows[slot + 1] == FULL
                    && rows[slot - ny] == FULL
                    && rows[slot + ny] == FULL;
                if enclosed {
                    self.flags[row] |= 1;
                    self.flags[row + nx - 1] |= 1 << 1;
                    self.surface_rows[slot] = [0, nx as i32 - 1];
                    continue;
                }
                self.mark_row(y, z);
            }
        }
    }

    /// Sets the open-face bits of the solid cells of one row, which must hold
    /// none yet, and the bounds of its surface cells.
    fn mark_row(&mut self, y: usize, z: usize) {
        let nx = self.dims[0] as usize;
        if nx != 0 {
            self.mark_span(y, z, 0, nx - 1);
        }
    }

    /// Works out the open-face bits of the cells from `first` through `last`
    /// along x of one row, whatever bits they held, and the bounds of the
    /// surface cells of the row. `first` is at most `last`, which is inside
    /// the grid.
    ///
    /// The bits of the cells are worked out a face at a time, each a pass
    /// over the cells and the cells across that face with no branch in it,
    /// into a buffer beside the flags, so the compiler does many cells at
    /// once.
    fn mark_span(&mut self, y: usize, z: usize, first: usize, last: usize) {
        /// Cells of a row whose bits fit a buffer on the stack.
        const STACK_ROW: usize = 512;
        let [nx, ny, nz] = self.dims.map(|n| n as usize);
        let stride_y = nx;
        let stride_z = nx * ny;
        let row = y * stride_y + z * stride_z;
        let count = last - first + 1;
        let mut stack = [0_u8; STACK_ROW];
        let mut heap = Vec::new();
        let bits: &mut [u8] = if count <= STACK_ROW {
            &mut stack[..count]
        } else {
            heap.resize(count, 0_u8);
            &mut heap
        };
        let flags = &self.flags;
        let current = &flags[row + first..=row + last];
        let open = |flag: u8| u8::from(flag & SOLID == 0);
        if first == 0 {
            bits[0] = 1;
            for (bit, &before) in bits[1..].iter_mut().zip(current) {
                *bit = open(before);
            }
        } else {
            for (bit, &before) in bits.iter_mut().zip(&flags[row + first - 1..]) {
                *bit = open(before);
            }
        }
        if last + 1 == nx {
            for (bit, &after) in bits.iter_mut().zip(&current[1..]) {
                *bit |= open(after) << 1;
            }
            bits[count - 1] |= 1 << 1;
        } else {
            for (bit, &after) in bits.iter_mut().zip(&flags[row + first + 1..]) {
                *bit |= open(after) << 1;
            }
        }
        let across = [
            (y > 0).then(|| row - stride_y),
            (y + 1 < ny).then(|| row + stride_y),
            (z > 0).then(|| row - stride_z),
            (z + 1 < nz).then(|| row + stride_z),
        ];
        for (face, start) in across.into_iter().enumerate() {
            let shift = face + 2;
            match start {
                Some(start) => {
                    for (bit, &other) in bits.iter_mut().zip(&flags[start + first..=start + last]) {
                        *bit |= open(other) << shift;
                    }
                }
                None => {
                    for bit in bits.iter_mut() {
                        *bit |= 1 << shift;
                    }
                }
            }
        }
        for (flag, &bit) in self.flags[row + first..=row + last]
            .iter_mut()
            .zip(bits.iter())
        {
            *flag = (*flag & SOLID) | (bit & 0_u8.wrapping_sub(*flag >> 7));
        }
        let slot = y + ny * z;
        let [was_first, was_last] = self.surface_rows[slot];
        let known = was_first <= was_last;
        let is_open = |flag: &u8| flag & OPEN_FACES != 0;
        let begin = if known && (was_first as usize) < first {
            Some(was_first as usize)
        } else {
            self.flags[row + first..row + nx]
                .iter()
                .position(is_open)
                .map(|at| first + at)
        };
        let end = if known && was_last as usize > last {
            Some(was_last as usize)
        } else {
            self.flags[row..=row + last].iter().rposition(is_open)
        };
        self.surface_rows[slot] = match (begin, end) {
            (Some(begin), Some(end)) => [begin as i32, end as i32],
            _ => [nx as i32, -1],
        };
    }

    /// Brings the collision data up to date with a grid whose palette ids
    /// `ids` differ from the ones the data was built from only inside the
    /// boxes of `changed`, each from its lowest cell through its highest,
    /// with the same extent, cell size and palette.
    ///
    /// The cells, their solid bits, their open faces, the surface rows and the
    /// count of solid cells are then what [`VoxelCollision::new`] builds from
    /// `ids`, at the cost of the cells that differ: the rows of the boxes are
    /// compared with the ones the data holds, and only the stretch of a row
    /// that differs, and the cells beside it, are worked out again. Nothing
    /// of the size of the grid is read, copied or allocated, so an impact
    /// that chips a large body rebuilds its collider around the chip. The
    /// material table keeps the entries it had and gains those the changed
    /// cells need.
    ///
    /// # Panics
    ///
    /// When `ids` does not hold one id per cell.
    pub fn patch(
        &mut self,
        ids: &[u8],
        physical: &[bool; PALETTE_SIZE],
        materials: &[Material],
        changed: &[([u32; 3], [u32; 3])],
    ) {
        assert_eq!(ids.len(), self.ids.len(), "one id per cell");
        let [nx, ny, nz] = self.dims.map(|n| n as usize);
        if nx == 0 || ny == 0 || nz == 0 {
            return;
        }
        let last = [nx - 1, ny - 1, nz - 1];
        let clamped =
            |corner: [u32; 3]| [0, 1, 2].map(|axis| (corner[axis] as usize).min(last[axis]));
        let mut highest = 0_u8;
        let mut spans: Vec<(usize, usize, usize)> = Vec::new();
        for &(low, high) in changed {
            let (from, to) = (clamped(low), clamped(high));
            for z in from[2]..=to[2] {
                for y in from[1]..=to[1] {
                    let row = nx * (y + ny * z);
                    let new = &ids[row + from[0]..=row + to[0]];
                    let old = &self.ids[row + from[0]..=row + to[0]];
                    if new == old {
                        continue;
                    }
                    let differs = |(new, old): (&u8, &u8)| new != old;
                    let begin = new.iter().zip(old).position(differs).unwrap_or(0);
                    let end = new.iter().zip(old).rposition(differs).unwrap_or(0);
                    let (begin, end) = (from[0] + begin, from[0] + end);
                    let cells = row + begin..=row + end;
                    let solid = |flags: &[u8]| flags.iter().filter(|&&flag| flag >= SOLID).count();
                    let was = solid(&self.flags[cells.clone()]);
                    self.ids[cells.clone()].copy_from_slice(&ids[cells.clone()]);
                    for (flag, &id) in self.flags[cells.clone()]
                        .iter_mut()
                        .zip(&ids[cells.clone()])
                    {
                        *flag = (*flag & OPEN_FACES) | u8::from(physical[usize::from(id)]) << 7;
                        highest = highest.max(id);
                    }
                    let is = solid(&self.flags[cells]);
                    self.solid_count = self.solid_count + is as u32 - was as u32;
                    self.uniform = None;
                    self.note_span([begin, y, z], end, &mut spans);
                }
            }
        }
        if spans.is_empty() {
            return;
        }
        let used = usize::from(highest) + 1;
        if self.materials.len() < used {
            let from = self.materials.len();
            self.materials.extend_from_slice(
                &materials[from.min(materials.len())..used.min(materials.len())],
            );
            self.materials.resize(used, Material::default());
        }
        self.remark(spans);
    }

    /// A copy of the data, its cells copied in parts as jobs of `each`,
    /// which calls the job it is handed once with every index below the
    /// count it is handed, on whatever threads it has. The cells of a
    /// building are tens of megabytes, which several threads copy several
    /// times faster than one.
    pub fn copy_with(&self, each: &dyn Fn(usize, &Part<'_>)) -> Self {
        /// Cells one job copies.
        const PART: usize = 1 << 20;
        let mut flags = vec![0_u8; self.flags.len()];
        let mut ids = vec![0_u8; self.ids.len()];
        {
            let parts: Vec<Mutex<(&mut [u8], &[u8])>> = flags
                .chunks_mut(PART)
                .zip(self.flags.chunks(PART))
                .chain(ids.chunks_mut(PART).zip(self.ids.chunks(PART)))
                .map(Mutex::new)
                .collect();
            each(parts.len(), &|index| {
                let mut part = parts[index].lock().unwrap_or_else(PoisonError::into_inner);
                let (to, from) = &mut *part;
                to.copy_from_slice(from);
            });
        }
        Self {
            dims: self.dims,
            size: self.size,
            flags,
            ids,
            surface_rows: self.surface_rows.clone(),
            materials: self.materials.clone(),
            solid_count: self.solid_count,
            uniform: self.uniform,
            mass: self.mass.clone(),
            surface_blocks: self.surface_blocks.clone(),
        }
    }

    /// Empties stretches of cells, each the linear index of its first cell
    /// and the number of cells that follow each other along x.
    ///
    /// The collision data is then what [`VoxelCollision::patch`] makes of it
    /// with the palette id zero, which is not solid, in those cells, at the
    /// cost of the stretches: no row is compared with another to find them.
    pub fn clear(&mut self, runs: impl IntoIterator<Item = (usize, usize)>) {
        let [nx, ny, nz] = self.dims.map(|n| n as usize);
        if nx == 0 || ny == 0 || nz == 0 {
            return;
        }
        let mut spans: Vec<(usize, usize, usize)> = Vec::new();
        for (start, len) in runs {
            let stop = (start + len).min(self.ids.len());
            let mut at = start;
            while at < stop {
                let row = at / nx;
                let until = stop.min((row + 1) * nx);
                let cells = at..until;
                let was = self.flags[cells.clone()]
                    .iter()
                    .filter(|&&flag| flag >= SOLID)
                    .count();
                if was > 0 || self.ids[cells.clone()].iter().any(|&id| id != 0) {
                    self.ids[cells.clone()].fill(0);
                    for flag in &mut self.flags[cells] {
                        *flag &= OPEN_FACES;
                    }
                    self.solid_count -= was as u32;
                    self.uniform = None;
                    let begin = at - row * nx;
                    let end = until - 1 - row * nx;
                    self.note_span([begin, row % ny, row / ny], end, &mut spans);
                }
                at = until;
            }
        }
        if !spans.is_empty() {
            self.remark(spans);
        }
    }

    /// Adds to `spans` the stretches whose open faces the change of the
    /// cells from `begin` through `end` along x of one row may change: the
    /// cells, the one before and the one after them, and the same cells of
    /// the four rows beside theirs.
    fn note_span(
        &self,
        [begin, y, z]: [usize; 3],
        end: usize,
        spans: &mut Vec<(usize, usize, usize)>,
    ) {
        let [nx, ny, nz] = self.dims.map(|n| n as usize);
        let (first, end) = (begin.saturating_sub(1), (end + 1).min(nx - 1));
        spans.push((y + ny * z, first, end));
        if y > 0 {
            spans.push((y - 1 + ny * z, first, end));
        }
        if y + 1 < ny {
            spans.push((y + 1 + ny * z, first, end));
        }
        if z > 0 {
            spans.push((y + ny * (z - 1), first, end));
        }
        if z + 1 < nz {
            spans.push((y + ny * (z + 1), first, end));
        }
    }

    /// Works out again the open faces of the cells of `spans`, each a row
    /// and its first and last cell along x, the surface rows and the surface
    /// blocks they lie in, after the solid bits of cells changed, and
    /// forgets the mass.
    fn remark(&mut self, mut spans: Vec<(usize, usize, usize)>) {
        let ny = self.dims[1] as usize;
        self.mass = OnceLock::new();
        spans.sort_unstable();
        spans.dedup_by(|later, earlier| {
            let same = later.0 == earlier.0;
            if same {
                earlier.1 = earlier.1.min(later.1);
                earlier.2 = earlier.2.max(later.2);
            }
            same
        });
        for &(row, first, end) in &spans {
            self.mark_span(row % ny, row / ny, first, end);
        }
        let up = blocks_along(ny);
        let mut stretches: Vec<(usize, usize, usize)> = spans
            .iter()
            .map(|&(row, first, end)| {
                let block_row = ((row % ny) >> BLOCK_SHIFT) + up * ((row / ny) >> BLOCK_SHIFT);
                (block_row, first >> BLOCK_SHIFT, end >> BLOCK_SHIFT)
            })
            .collect();
        stretches.sort_unstable();
        stretches.dedup_by(|later, earlier| {
            let same = later.0 == earlier.0;
            if same {
                earlier.1 = earlier.1.min(later.1);
                earlier.2 = earlier.2.max(later.2);
            }
            same
        });
        for &(block_row, first, end) in &stretches {
            let (y, z) = (
                (block_row % up) << BLOCK_SHIFT,
                (block_row / up) << BLOCK_SHIFT,
            );
            self.mark_blocks([first << BLOCK_SHIFT, y, z], [end << BLOCK_SHIFT, y, z]);
        }
    }

    /// Sums the cells into a mass, a centre of mass and an inertia tensor,
    /// each cell a solid cube of its own density. The cells are gathered by
    /// palette id first, so a cell costs a few additions.
    fn compute_mass(&self) -> VoxelMass {
        #[derive(Clone, Copy, Default)]
        struct Moments {
            count: f64,
            sum: [f64; 3],
            product: [f64; 6],
        }
        let dims = self.dims;
        let half = self.half_extents();
        let mut moments = vec![Moments::default(); self.materials.len()];
        let mut index = 0;
        for z in 0..dims[2] {
            for y in 0..dims[1] {
                for x in 0..dims[0] {
                    if self.flags[index] & SOLID != 0 {
                        let bucket = &mut moments[usize::from(self.ids[index])];
                        let r = [
                            (f64::from(x) + 0.5) * f64::from(self.size) - f64::from(half.x),
                            (f64::from(y) + 0.5) * f64::from(self.size) - f64::from(half.y),
                            (f64::from(z) + 0.5) * f64::from(self.size) - f64::from(half.z),
                        ];
                        bucket.count += 1.0;
                        for (sum, value) in bucket.sum.iter_mut().zip(r) {
                            *sum += value;
                        }
                        bucket.product[0] += r[0] * r[0];
                        bucket.product[1] += r[1] * r[1];
                        bucket.product[2] += r[2] * r[2];
                        bucket.product[3] += r[0] * r[1];
                        bucket.product[4] += r[0] * r[2];
                        bucket.product[5] += r[1] * r[2];
                    }
                    index += 1;
                }
            }
        }
        let volume = f64::from(self.size).powi(3);
        let mut total = 0.0_f64;
        let mut weighted = [0.0_f64; 3];
        let mut second = [0.0_f64; 6];
        let mut own = 0.0_f64;
        for (id, bucket) in moments.iter().enumerate() {
            if bucket.count == 0.0 {
                continue;
            }
            let density = f64::from(self.materials[id].density);
            let weight = density * volume;
            total += weight * bucket.count;
            for (total_sum, value) in weighted.iter_mut().zip(bucket.sum) {
                *total_sum += weight * value;
            }
            for (term, value) in second.iter_mut().zip(bucket.product) {
                *term += weight * value;
            }
            own += weight * bucket.count;
        }
        if total <= 0.0 {
            return VoxelMass::default();
        }
        let center = [
            weighted[0] / total,
            weighted[1] / total,
            weighted[2] / total,
        ];
        let cell_inertia = own * f64::from(self.size).powi(2) / 6.0;
        let about =
            |a: usize, b: usize, index: usize| second[index] - total * center[a] * center[b];
        let xx = about(0, 0, 0);
        let yy = about(1, 1, 1);
        let zz = about(2, 2, 2);
        let xy = about(0, 1, 3);
        let xz = about(0, 2, 4);
        let yz = about(1, 2, 5);
        VoxelMass {
            mass: total as f32,
            center: Vec3::new(center[0] as f32, center[1] as f32, center[2] as f32),
            inertia: Basis::new(
                Vec3::new((yy + zz + cell_inertia) as f32, -xy as f32, -xz as f32),
                Vec3::new(-xy as f32, (xx + zz + cell_inertia) as f32, -yz as f32),
                Vec3::new(-xz as f32, -yz as f32, (xx + yy + cell_inertia) as f32),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bits that look random, from a counter.
    fn scramble(value: u32) -> u32 {
        let mut state = value.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
        state ^= state >> 15;
        state = state.wrapping_mul(0x2C1B_3C6D);
        state ^ (state >> 13)
    }

    /// The flags a cell should have, worked out from its six neighbours.
    fn expected_flags(collision: &VoxelCollision, solid: &[bool], x: i32, y: i32, z: i32) -> u8 {
        let [nx, ny, nz] = collision.dims().map(|side| side as i32);
        let at = |x: i32, y: i32, z: i32| {
            x >= 0
                && y >= 0
                && z >= 0
                && x < nx
                && y < ny
                && z < nz
                && solid[(x + nx * (y + ny * z)) as usize]
        };
        if !at(x, y, z) {
            return 0;
        }
        SOLID
            | u8::from(!at(x - 1, y, z))
            | u8::from(!at(x + 1, y, z)) << 1
            | u8::from(!at(x, y - 1, z)) << 2
            | u8::from(!at(x, y + 1, z)) << 3
            | u8::from(!at(x, y, z - 1)) << 4
            | u8::from(!at(x, y, z + 1)) << 5
    }

    #[test]
    fn open_faces_match_the_neighbours_of_every_cell() {
        let dims = [6_u32, 7, 5];
        let mut physical = [false; PALETTE_SIZE];
        physical[1] = true;
        let materials = [Material::default(); 2];
        for fill in [0_u32, 30, 70, 96, 100] {
            let ids: Vec<u8> = (0..210_u32)
                .map(|index| u8::from(scramble(index + fill * 977) % 100 < fill))
                .collect();
            let solid: Vec<bool> = ids.iter().map(|id| *id == 1).collect();
            let collision = VoxelCollision::new(dims, 0.1, ids, &physical, &materials);
            for z in 0..5 {
                for y in 0..7 {
                    let mut open = Vec::new();
                    for x in 0..6 {
                        let flags = collision.flags_at(x, y, z);
                        assert_eq!(
                            flags,
                            expected_flags(&collision, &solid, x, y, z),
                            "fill {fill} at {x} {y} {z}"
                        );
                        if flags & OPEN_FACES != 0 {
                            open.push(x);
                        }
                    }
                    let range = collision.surface_range(y, z, 0, 5);
                    assert_eq!(open.first().copied().unwrap_or(6), *range.start());
                    assert_eq!(open.last().copied().unwrap_or(-1), *range.end());
                }
            }
        }
    }

    /// Whether any cell from `low` through `high` has an open face, found by
    /// looking at every cell.
    fn open_within(collision: &VoxelCollision, low: [i32; 3], high: [i32; 3]) -> bool {
        (low[2]..=high[2]).any(|z| {
            (low[1]..=high[1])
                .any(|y| (low[0]..=high[0]).any(|x| collision.flags_at(x, y, z) & OPEN_FACES != 0))
        })
    }

    #[test]
    fn the_surface_map_never_denies_a_surface_and_follows_a_patch() {
        let dims = [13_u32, 9, 11];
        let count = 13 * 9 * 11;
        let mut physical = [false; PALETTE_SIZE];
        physical[1] = true;
        let materials = [Material::default(); 2];
        let mut ids: Vec<u8> = (0..count)
            .map(|index| u8::from(scramble(index) % 100 < 4))
            .collect();
        let mut collision = VoxelCollision::new(dims, 0.1, ids.clone(), &physical, &materials);
        let check = |collision: &VoxelCollision| {
            let mut denied = 0;
            for seed in 0..600_u32 {
                let corner =
                    [0, 1, 2].map(|axis| (scramble(seed * 7 + axis) % dims[axis as usize]) as i32);
                let extent = [0, 1, 2].map(|axis| (scramble(seed * 13 + axis + 3) % 4) as i32);
                let high = [0, 1, 2]
                    .map(|axis: usize| (corner[axis] + extent[axis]).min(dims[axis] as i32 - 1));
                let found = collision.surface_within(corner, high);
                assert!(found || !open_within(collision, corner, high));
                denied += u32::from(!found);
            }
            assert!(denied > 0);
        };
        check(&collision);
        let changed = [([2_u32, 1, 3], [6_u32, 4, 5]), ([9, 6, 8], [12, 8, 10])];
        for (index, id) in ids.iter_mut().enumerate() {
            let cell = [index % 13, index / 13 % 9, index / (13 * 9)];
            let inside = changed.iter().any(|(low, high)| {
                (0..3).all(|axis| (low[axis] as usize..=high[axis] as usize).contains(&cell[axis]))
            });
            if inside {
                *id = u8::from(scramble(index as u32 + 5000) % 100 < 50);
            }
        }
        collision.patch(&ids, &physical, &materials, &changed);
        check(&collision);
        let rebuilt = VoxelCollision::new(dims, 0.1, ids, &physical, &materials);
        assert_eq!(collision.surface_blocks, rebuilt.surface_blocks);
        assert!(collision.same_cells(&rebuilt));
    }
}
