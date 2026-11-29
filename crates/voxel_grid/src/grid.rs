//! The dense grid of palette-indexed voxels.

use voxel_math::{Basis, Transform, Vec3};

use crate::error::Error;
use crate::fracture::Run;
use crate::material::Material;

/// The edge of one voxel in metres.
pub const VOXEL_SIZE_METERS: f32 = 0.1;

/// The largest extent of a grid along an axis.
pub const MAX_DIM: u32 = 256;

/// The number of palette entries.
pub const PALETTE_SIZE: usize = 256;

/// The extent of a grid in voxels per axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dims {
    /// The extent along x.
    pub x: u32,
    /// The extent along y.
    pub y: u32,
    /// The extent along z.
    pub z: u32,
}

impl Dims {
    /// The number of voxels.
    pub const fn volume(self) -> usize {
        self.x as usize * self.y as usize * self.z as usize
    }

    /// Whether every extent is within `[1, MAX_DIM]`.
    const fn is_valid(self) -> bool {
        self.x > 0
            && self.y > 0
            && self.z > 0
            && self.x <= MAX_DIM
            && self.y <= MAX_DIM
            && self.z <= MAX_DIM
    }
}

/// An integer voxel coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Coord {
    /// The position along x.
    pub x: u32,
    /// The position along y.
    pub y: u32,
    /// The position along z.
    pub z: u32,
}

/// An inclusive box of voxel coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct CellBox {
    /// The corner with the smallest coordinates.
    pub min: Coord,
    /// The corner with the largest coordinates.
    pub max: Coord,
}

/// A dense grid of palette-indexed voxels with a pose and a versioned palette.
#[derive(Clone, Debug)]
pub struct Grid {
    /// The extent.
    dims: Dims,
    /// The pose.
    transform: Transform,
    /// Every voxel, x fastest, then y, then z.
    cells: Vec<u8>,
    /// The palette, always [`PALETTE_SIZE`] entries.
    palette: Vec<Material>,
    /// Bumped by every voxel or palette write.
    version: u64,
    /// Bumped when the pose changes.
    transform_version: u64,
}

impl Grid {
    /// Creates an empty grid.
    ///
    /// # Errors
    ///
    /// [`Error::DimensionOutOfRange`] when an extent is outside `[1, 256]` and
    /// [`Error::PaletteSizeMismatch`] when the palette is not 256 entries.
    pub fn new(dims: Dims, origin: Vec3, palette: &[Material]) -> Result<Self, Error> {
        if !dims.is_valid() {
            return Err(Error::DimensionOutOfRange);
        }
        if palette.len() != PALETTE_SIZE {
            return Err(Error::PaletteSizeMismatch);
        }
        Ok(Self {
            dims,
            transform: Transform::new(Basis::IDENTITY, origin),
            cells: vec![0; dims.volume()],
            palette: palette.to_vec(),
            version: 1,
            transform_version: 1,
        })
    }

    /// Creates a grid that owns the given voxels, x fastest, then y, then z,
    /// without copying them. The palette is copied.
    ///
    /// # Errors
    ///
    /// [`Error::DimensionOutOfRange`] when an extent is outside `[1, 256]`,
    /// [`Error::PaletteSizeMismatch`] when the palette is not 256 entries and
    /// [`Error::CellCountMismatch`] when the count of voxels differs from the
    /// volume.
    pub fn from_cells(
        dims: Dims,
        origin: Vec3,
        palette: &[Material],
        cells: Vec<u8>,
    ) -> Result<Self, Error> {
        if !dims.is_valid() {
            return Err(Error::DimensionOutOfRange);
        }
        if palette.len() != PALETTE_SIZE {
            return Err(Error::PaletteSizeMismatch);
        }
        if cells.len() != dims.volume() {
            return Err(Error::CellCountMismatch);
        }
        Ok(Self {
            dims,
            transform: Transform::new(Basis::IDENTITY, origin),
            cells,
            palette: palette.to_vec(),
            version: 1,
            transform_version: 1,
        })
    }

    /// The extent.
    pub const fn dims(&self) -> Dims {
        self.dims
    }

    /// The pose.
    pub const fn transform(&self) -> &Transform {
        &self.transform
    }

    /// Sets the pose, bumping the pose version when it changes.
    pub fn set_transform(&mut self, transform: &Transform) {
        if self.transform == *transform {
            return;
        }
        self.transform = *transform;
        self.transform_version += 1;
    }

    /// Whether a coordinate lies inside the grid.
    pub const fn contains(&self, coord: Coord) -> bool {
        coord.x < self.dims.x && coord.y < self.dims.y && coord.z < self.dims.z
    }

    /// The linear index of a coordinate inside the grid.
    pub const fn index_of(&self, coord: Coord) -> usize {
        coord.x as usize
            + self.dims.x as usize * (coord.y as usize + self.dims.y as usize * coord.z as usize)
    }

    /// The coordinate of a linear index.
    pub const fn coord_of(&self, index: usize) -> Coord {
        let width = self.dims.x as usize;
        let height = self.dims.y as usize;
        Coord {
            x: (index % width) as u32,
            y: (index / width % height) as u32,
            z: (index / width / height) as u32,
        }
    }

    /// The material at a coordinate.
    ///
    /// # Errors
    ///
    /// [`Error::CoordinateOutsideGrid`] when the coordinate is outside.
    pub fn get(&self, coord: Coord) -> Result<u8, Error> {
        if !self.contains(coord) {
            return Err(Error::CoordinateOutsideGrid);
        }
        self.cells
            .get(self.index_of(coord))
            .copied()
            .ok_or(Error::CoordinateOutsideGrid)
    }

    /// Writes the material at a coordinate and bumps the version.
    ///
    /// # Errors
    ///
    /// [`Error::CoordinateOutsideGrid`] when the coordinate is outside.
    pub fn set(&mut self, coord: Coord, material: u8) -> Result<(), Error> {
        if !self.contains(coord) {
            return Err(Error::CoordinateOutsideGrid);
        }
        let index = self.index_of(coord);
        let cell = self
            .cells
            .get_mut(index)
            .ok_or(Error::CoordinateOutsideGrid)?;
        *cell = material;
        self.version += 1;
        Ok(())
    }

    /// Writes one material across an inclusive box and bumps the version.
    ///
    /// # Errors
    ///
    /// [`Error::BoxOutsideGrid`] when a corner is outside and
    /// [`Error::BoxInverted`] when the maximum is below the minimum.
    pub fn fill(&mut self, cell_box: CellBox, material: u8) -> Result<(), Error> {
        if !self.contains(cell_box.min) || !self.contains(cell_box.max) {
            return Err(Error::BoxOutsideGrid);
        }
        let CellBox { min, max } = cell_box;
        if max.x < min.x || max.y < min.y || max.z < min.z {
            return Err(Error::BoxInverted);
        }
        for z in min.z..=max.z {
            for y in min.y..=max.y {
                let row = self.index_of(Coord { x: min.x, y, z });
                let length = (max.x - min.x) as usize + 1;
                if let Some(cells) = self.cells.get_mut(row..row + length) {
                    cells.fill(material);
                }
            }
        }
        self.version += 1;
        Ok(())
    }

    /// Replaces every voxel and bumps the version.
    ///
    /// # Errors
    ///
    /// [`Error::CellCountMismatch`] when the count differs from the volume.
    pub fn set_cells(&mut self, cells: &[u8]) -> Result<(), Error> {
        if cells.len() != self.cells.len() {
            return Err(Error::CellCountMismatch);
        }
        self.cells.copy_from_slice(cells);
        self.version += 1;
        Ok(())
    }

    /// Clears every voxel the predicate rejects and bumps the version when one
    /// was cleared.
    pub fn retain_cells(&mut self, mut keep: impl FnMut(usize) -> bool) {
        let mut cleared = false;
        for (index, cell) in self.cells.iter_mut().enumerate() {
            if *cell != 0 && !keep(index) {
                *cell = 0;
                cleared = true;
            }
        }
        if cleared {
            self.version += 1;
        }
    }

    /// Clears every voxel outside `runs`, which are in grid order and do not
    /// overlap, and bumps the version when one was cleared.
    pub(crate) fn retain_runs(&mut self, runs: &[Run]) {
        let mut cleared = false;
        let mut next = 0;
        let mut clear = |cells: &mut [u8], from: usize, to: usize| {
            if let Some(gap) = cells.get_mut(from..to)
                && gap.iter().any(|cell| *cell != 0)
            {
                gap.fill(0);
                cleared = true;
            }
        };
        for run in runs {
            clear(&mut self.cells, next, run.start);
            next = run.start + run.len;
        }
        let end = self.cells.len();
        clear(&mut self.cells, next, end);
        if cleared {
            self.version += 1;
        }
    }

    /// Replaces one palette entry and bumps the version.
    pub fn set_material(&mut self, id: u8, material: Material) {
        if let Some(entry) = self.palette.get_mut(usize::from(id)) {
            *entry = material;
        }
        self.version += 1;
    }

    /// Replaces the whole palette and bumps the version.
    ///
    /// # Errors
    ///
    /// [`Error::PaletteSizeMismatch`] when the palette is not 256 entries.
    pub fn set_palette(&mut self, palette: &[Material]) -> Result<(), Error> {
        if palette.len() != PALETTE_SIZE {
            return Err(Error::PaletteSizeMismatch);
        }
        self.palette.copy_from_slice(palette);
        self.version += 1;
        Ok(())
    }

    /// Every voxel, x fastest, then y, then z.
    pub fn cells(&self) -> &[u8] {
        &self.cells
    }

    /// The palette.
    pub fn palette(&self) -> &[Material] {
        &self.palette
    }

    /// The content version.
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// The pose version.
    pub const fn transform_version(&self) -> u64 {
        self.transform_version
    }

    /// Copies the voxels of a group of runs into a grid of the group's own
    /// bounds with the same palette and an identity pose.
    pub(crate) fn extract(&self, runs: &[Run], min: Coord, max: Coord) -> Self {
        let dims = Dims {
            x: max.x - min.x + 1,
            y: max.y - min.y + 1,
            z: max.z - min.z + 1,
        };
        let mut piece = Self {
            dims,
            transform: Transform::IDENTITY,
            cells: vec![0; dims.volume()],
            palette: self.palette.clone(),
            version: 1,
            transform_version: 1,
        };
        for run in runs {
            let coord = self.coord_of(run.start);
            let local = Coord {
                x: coord.x - min.x,
                y: coord.y - min.y,
                z: coord.z - min.z,
            };
            let target = piece.index_of(local);
            if let (Some(cells), Some(source)) = (
                piece.cells.get_mut(target..target + run.len),
                self.cells.get(run.start..run.start + run.len),
            ) {
                cells.copy_from_slice(source);
            }
        }
        piece.version += 1;
        piece
    }
}
