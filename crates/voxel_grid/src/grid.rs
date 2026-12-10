//! The dense grid of palette-indexed voxels.

use std::sync::Arc;

use voxel_math::{Basis, Transform, Vec3};

use crate::error::Error;
use crate::fracture::Run;
use crate::material::Material;

/// The edge of one voxel in metres.
pub const VOXEL_SIZE_METERS: f32 = 0.1;

/// The largest extent of a grid along an axis.
pub const MAX_DIM: u32 = 512;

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

/// Most boxes of changed cells a grid remembers; older ones are united.
const EDIT_LOG: usize = 256;

/// The cells an edit may have changed, and the version it left the grid at.
#[derive(Clone, Copy, Debug)]
struct Edit {
    /// The content version of the grid after the edit.
    version: u64,
    /// A box that holds every cell the edit changed.
    cells: CellBox,
}

/// Which cells the latest edits of a grid changed, so that what is derived
/// from the cells can be brought up to date where they changed and nowhere
/// else.
#[derive(Clone, Debug)]
struct EditLog {
    /// The content version from which on every change of a cell is in
    /// `entries`.
    from: u64,
    /// The edits since `from`, oldest first. An entry holds every cell
    /// changed between the version of the entry before it and its own.
    entries: Vec<Edit>,
}

impl EditLog {
    /// A log that knows nothing of what came before `version`.
    const fn starting_at(version: u64) -> Self {
        Self {
            from: version,
            entries: Vec::new(),
        }
    }

    /// Notes that the edit that left the grid at `version` changed cells of
    /// `cells` at most. Once the log is full its two oldest entries become
    /// one that holds the cells of both, so the log never forgets a change it
    /// held and the latest edits stay as small as they were.
    fn record(&mut self, version: u64, cells: CellBox) {
        if self.entries.len() >= EDIT_LOG {
            let oldest = self.entries.remove(0);
            if let Some(next) = self.entries.first_mut() {
                next.cells = united(next.cells, oldest.cells);
            }
        }
        self.entries.push(Edit { version, cells });
    }

    /// Forgets every edit: an edit that left the grid at `version` changed
    /// more than a box says.
    fn cut(&mut self, version: u64) {
        self.entries.clear();
        self.from = version;
    }

    /// Boxes that between them hold every cell changed after `version`; none
    /// when the log does not reach back that far or holds no edit after it.
    fn since(&self, version: u64) -> Vec<CellBox> {
        if version < self.from {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter(|edit| edit.version > version)
            .map(|edit| edit.cells)
            .collect()
    }
}

/// Most boxes one clearing of a grid is told apart into.
const CLEARED_BOXES: usize = 128;

/// Rows and layers along a side of the tiles the boxes of a clearing are
/// kept within, as a power of two.
const CLEARED_TILE_SHIFT: u32 = 4;

/// Whether two boxes overlap or lie within a cell of each other on every
/// axis.
const fn near(a: CellBox, b: CellBox) -> bool {
    a.min.x <= b.max.x + 1
        && b.min.x <= a.max.x + 1
        && a.min.y <= b.max.y + 1
        && b.min.y <= a.max.y + 1
        && a.min.z <= b.max.z + 1
        && b.min.z <= a.max.z + 1
}

/// The number of cells of a box.
const fn cells_of(cells: CellBox) -> u64 {
    (cells.max.x - cells.min.x + 1) as u64
        * (cells.max.y - cells.min.y + 1) as u64
        * (cells.max.z - cells.min.z + 1) as u64
}

/// Adds a box to boxes of which there are to be at most `most`: to one it
/// overlaps or adjoins, else as a box of its own while there are fewer than
/// `most`, else to the one that grows least by it.
fn absorb(boxes: &mut Vec<CellBox>, cells: CellBox, most: usize) {
    let found = boxes.iter().position(|held| near(*held, cells));
    match found {
        Some(index) => boxes[index] = united(boxes[index], cells),
        None if boxes.len() < most => boxes.push(cells),
        None => {
            let nearest = boxes
                .iter_mut()
                .min_by_key(|held| cells_of(united(**held, cells)) - cells_of(**held));
            if let Some(held) = nearest {
                *held = united(*held, cells);
            }
        }
    }
}

/// Boxes that between them hold every cell of `boxes`, at most `most` of
/// them: each box, in order, joins one it overlaps or adjoins, else stays a
/// box of its own while there are fewer than `most`, else joins the one
/// that grows least by it. For what costs a box more than it costs a cell,
/// as waking what rests near each changed box of a body does.
pub fn fewer_boxes(boxes: &[CellBox], most: usize) -> Vec<CellBox> {
    if boxes.len() <= most {
        return boxes.to_vec();
    }
    let mut fewer = Vec::with_capacity(most);
    for cells in boxes {
        absorb(&mut fewer, *cells, most.max(1));
    }
    fewer
}

/// The boxes of the cells one clearing of a grid cleared, as they are found
/// row by row.
///
/// A box holds cleared cells that overlap or adjoin each other and lie in
/// one tile of [`CLEARED_TILE_SHIFT`] rows by as many layers. A hole, a
/// crack or a piece that came away is then boxed close to its shape, tile
/// by tile, and not by the one box around all of it, most of which nothing
/// changed in: what is derived from the cells is redone where they changed
/// and not across the grid between the corners of the change.
struct Cleared {
    /// The boxes, in the order their first cells were cleared.
    boxes: Vec<CellBox>,
    /// The boxes that began in each tile, by tile.
    tiles: Vec<Vec<u32>>,
    /// Tiles along y.
    across: usize,
}

impl Cleared {
    /// No boxes, for a grid of `dims`.
    fn new(dims: Dims) -> Self {
        let across = (dims.y >> CLEARED_TILE_SHIFT) as usize + 1;
        let up = (dims.z >> CLEARED_TILE_SHIFT) as usize + 1;
        Self {
            boxes: Vec::new(),
            tiles: vec![Vec::new(); across * up],
            across,
        }
    }

    /// Adds the cleared cells of one row, `cells`: to a box of its tile it
    /// overlaps or adjoins, else as a box of its own while there are fewer
    /// than [`CLEARED_BOXES`], else to the box of its tile that grows least
    /// by it, and only when its tile has none to the box that does among
    /// all, which is the box of its tile from then on. A change that clears
    /// a building apart, hundreds of thousands of rows, then costs each row
    /// the boxes of one tile.
    fn absorb(&mut self, cells: CellBox) {
        let tile = (cells.min.y >> CLEARED_TILE_SHIFT) as usize
            + self.across * (cells.min.z >> CLEARED_TILE_SHIFT) as usize;
        let Some(members) = self.tiles.get_mut(tile) else {
            return;
        };
        let boxes = &mut self.boxes;
        let grown = |held: CellBox| cells_of(united(held, cells)) - cells_of(held);
        let found = members
            .iter()
            .map(|&index| index as usize)
            .find(|&index| boxes.get(index).is_some_and(|held| near(*held, cells)));
        if let Some(index) = found {
            boxes[index] = united(boxes[index], cells);
        } else if boxes.len() < CLEARED_BOXES {
            members.push(boxes.len() as u32);
            boxes.push(cells);
        } else if let Some(index) = members
            .iter()
            .map(|&index| index as usize)
            .filter(|&index| index < boxes.len())
            .min_by_key(|&index| grown(boxes[index]))
        {
            boxes[index] = united(boxes[index], cells);
        } else if let Some(index) = (0..boxes.len()).min_by_key(|&index| grown(boxes[index])) {
            boxes[index] = united(boxes[index], cells);
            members.push(index as u32);
        }
    }
}

/// One in the low bit of every byte of a word.
const LOW_BITS: u64 = 0x0101_0101_0101_0101;

/// One in the high bit of every byte of a word.
const HIGH_BITS: u64 = 0x8080_8080_8080_8080;

/// The index of the first cell of a row that is not zero. Cells are read
/// eight at a time, so a long empty stretch costs an eighth of its cells.
pub(crate) fn first_solid(row: &[u8]) -> Option<usize> {
    let (words, rest) = row.as_chunks::<8>();
    for (index, bytes) in words.iter().enumerate() {
        let word = u64::from_le_bytes(*bytes);
        if word != 0 {
            return Some(index * 8 + (word.trailing_zeros() / 8) as usize);
        }
    }
    rest.iter()
        .position(|cell| *cell != 0)
        .map(|index| words.len() * 8 + index)
}

/// The index of the first cell of a row that is zero. Cells are read eight
/// at a time, so a long solid stretch costs an eighth of its cells.
pub(crate) fn first_empty(row: &[u8]) -> Option<usize> {
    let (words, rest) = row.as_chunks::<8>();
    for (index, bytes) in words.iter().enumerate() {
        let word = u64::from_le_bytes(*bytes);
        let zeros = word.wrapping_sub(LOW_BITS) & !word & HIGH_BITS;
        if zeros != 0 {
            return Some(index * 8 + (zeros.trailing_zeros() / 8) as usize);
        }
    }
    rest.iter()
        .position(|cell| *cell == 0)
        .map(|index| words.len() * 8 + index)
}

/// The smallest box that holds two boxes.
const fn united(a: CellBox, b: CellBox) -> CellBox {
    /// The smaller of two numbers.
    const fn least(a: u32, b: u32) -> u32 {
        if a < b { a } else { b }
    }
    /// The larger of two numbers.
    const fn most(a: u32, b: u32) -> u32 {
        if a > b { a } else { b }
    }
    CellBox {
        min: Coord {
            x: least(a.min.x, b.min.x),
            y: least(a.min.y, b.min.y),
            z: least(a.min.z, b.min.z),
        },
        max: Coord {
            x: most(a.max.x, b.max.x),
            y: most(a.max.y, b.max.y),
            z: most(a.max.z, b.max.z),
        },
    }
}

/// Which palette ids a grid may hold: one bit an id. An id whose voxels were
/// all cleared may still be marked, so the set never misses an id that is
/// there.
#[derive(Clone, Copy, Debug, Default)]
struct Present([u64; 4]);

impl Present {
    /// Marks an id.
    const fn add(&mut self, id: u8) {
        self.0[(id >> 6) as usize] |= 1 << (id & 63);
    }

    /// The ids of the voxels of `cells`.
    fn of(cells: &[u8]) -> Self {
        let mut present = Self::default();
        let mut last = 0;
        for &id in cells {
            if id != last {
                present.add(id);
                last = id;
            }
        }
        present
    }

    /// Whether an id is marked.
    const fn holds(&self, id: u8) -> bool {
        self.0[(id >> 6) as usize] & (1 << (id & 63)) != 0
    }
}

/// The coordinate of a linear index in a grid of `dims`.
const fn coord_in(dims: Dims, index: usize) -> Coord {
    let width = dims.x as usize;
    let height = dims.y as usize;
    Coord {
        x: (index % width) as u32,
        y: (index / width % height) as u32,
        z: (index / width / height) as u32,
    }
}

/// A dense grid of palette-indexed voxels with a pose and a versioned palette.
///
/// The palette is shared until it is written: a clone of a grid and the
/// pieces a fracture cuts from it hold the palette of their source, and the
/// first palette write of any of them copies it for that grid alone. The
/// voxels of a clone are shared the same way, so cloning a grid of millions
/// of voxels costs nothing until one of the two is written, which copies
/// them for the one written: a clone is a picture of the grid as it was,
/// which another thread may read while the grid goes on being used.
#[derive(Clone, Debug)]
pub struct Grid {
    /// The extent.
    dims: Dims,
    /// The pose.
    transform: Transform,
    /// Every voxel, x fastest, then y, then z.
    cells: Arc<Vec<u8>>,
    /// The palette, always [`PALETTE_SIZE`] entries.
    palette: Arc<Vec<Material>>,
    /// Bumped by every voxel or palette write.
    version: u64,
    /// Bumped by every palette write.
    palette_version: u64,
    /// Bumped when the pose changes.
    transform_version: u64,
    /// Which cells the latest voxel writes changed.
    edits: EditLog,
    /// The content version at which every voxel was known to be joined to
    /// every other through faces; zero while that was never known.
    connected_at: u64,
    /// The palette ids the voxels may have.
    present: Present,
}

impl Grid {
    /// Creates an empty grid.
    ///
    /// # Errors
    ///
    /// [`Error::DimensionOutOfRange`] when an extent is outside `[1, 512]` and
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
            cells: Arc::new(vec![0; dims.volume()]),
            palette: Arc::new(palette.to_vec()),
            version: 1,
            palette_version: 1,
            transform_version: 1,
            edits: EditLog::starting_at(1),
            connected_at: 0,
            present: Present::default(),
        })
    }

    /// Creates a grid that owns the given voxels, x fastest, then y, then z,
    /// without copying them. The palette is copied.
    ///
    /// # Errors
    ///
    /// [`Error::DimensionOutOfRange`] when an extent is outside `[1, 512]`,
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
        let present = Present::of(&cells);
        Ok(Self {
            dims,
            transform: Transform::new(Basis::IDENTITY, origin),
            cells: Arc::new(cells),
            palette: Arc::new(palette.to_vec()),
            version: 1,
            palette_version: 1,
            transform_version: 1,
            edits: EditLog::starting_at(1),
            connected_at: 0,
            present,
        })
    }

    /// Creates an empty grid that shares the palette of `source`, at its
    /// palette version, without copying it: for making many grids of one
    /// palette, each of which then costs its voxels alone.
    ///
    /// # Errors
    ///
    /// [`Error::DimensionOutOfRange`] when an extent is outside `[1, 512]`.
    pub fn with_palette_of(dims: Dims, origin: Vec3, source: &Self) -> Result<Self, Error> {
        if !dims.is_valid() {
            return Err(Error::DimensionOutOfRange);
        }
        Ok(Self {
            dims,
            transform: Transform::new(Basis::IDENTITY, origin),
            cells: Arc::new(vec![0; dims.volume()]),
            palette: Arc::clone(&source.palette),
            version: 1,
            palette_version: source.palette_version,
            transform_version: 1,
            edits: EditLog::starting_at(1),
            connected_at: 0,
            present: Present::default(),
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
        coord_in(self.dims, index)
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
        let cell = Arc::make_mut(&mut self.cells)
            .get_mut(index)
            .ok_or(Error::CoordinateOutsideGrid)?;
        *cell = material;
        self.present.add(material);
        self.version += 1;
        self.edits.record(
            self.version,
            CellBox {
                min: coord,
                max: coord,
            },
        );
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
        let (width, height) = (self.dims.x as usize, self.dims.y as usize);
        let length = (max.x - min.x) as usize + 1;
        let voxels = Arc::make_mut(&mut self.cells);
        for z in min.z..=max.z {
            for y in min.y..=max.y {
                let row = min.x as usize + width * (y as usize + height * z as usize);
                if let Some(cells) = voxels.get_mut(row..row + length) {
                    cells.fill(material);
                }
            }
        }
        self.present.add(material);
        self.version += 1;
        self.edits.record(self.version, cell_box);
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
        match Arc::get_mut(&mut self.cells) {
            Some(own) => own.copy_from_slice(cells),
            None => self.cells = Arc::new(cells.to_vec()),
        }
        self.present = Present::of(cells);
        self.version += 1;
        self.edits.cut(self.version);
        Ok(())
    }

    /// Clears every voxel the predicate rejects and bumps the version when one
    /// was cleared.
    pub fn retain_cells(&mut self, mut keep: impl FnMut(usize) -> bool) {
        let mut cleared: Option<CellBox> = None;
        let dims = self.dims;
        let voxels = Arc::make_mut(&mut self.cells);
        for (index, voxel) in voxels.iter_mut().enumerate() {
            if *voxel != 0 && !keep(index) {
                *voxel = 0;
                let coord = coord_in(dims, index);
                let cell = CellBox {
                    min: coord,
                    max: coord,
                };
                cleared = Some(cleared.map_or(cell, |cells| united(cells, cell)));
            }
        }
        if let Some(cells) = cleared {
            self.version += 1;
            self.edits.record(self.version, cells);
        }
    }

    /// Replaces one palette entry and bumps the version.
    pub fn set_material(&mut self, id: u8, material: Material) {
        if let Some(entry) = Arc::make_mut(&mut self.palette).get_mut(usize::from(id)) {
            *entry = material;
        }
        self.version += 1;
        self.palette_version += 1;
        self.edits.cut(self.version);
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
        Arc::make_mut(&mut self.palette).copy_from_slice(palette);
        self.version += 1;
        self.palette_version += 1;
        self.edits.cut(self.version);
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

    /// The least finite strength among the materials the voxels may have, in
    /// pascals; infinite when none of them breaks. A material whose voxels
    /// were all cleared may still count, so no voxel is weaker than this.
    pub fn weakest_strength(&self) -> f32 {
        self.palette
            .iter()
            .enumerate()
            .skip(1)
            .filter(|&(id, entry)| {
                entry.strength.is_finite()
                    && u8::try_from(id).is_ok_and(|id| self.present.holds(id))
            })
            .fold(f32::INFINITY, |least, (_, entry)| least.min(entry.strength))
    }

    /// The content version.
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Boxes that between them hold every voxel written since the grid had
    /// the content version `version`, for bringing what was derived from the
    /// voxels up to date where they changed and nowhere else.
    ///
    /// Empty when that is not known, and everything must be taken as changed:
    /// the grid remembers its latest writes only, a write of the palette or
    /// of every voxel at once is not a box, and a version that is not below
    /// the current one has nothing after it.
    pub fn cells_changed_since(&self, version: u64) -> Vec<CellBox> {
        self.edits.since(version)
    }

    /// The palette version, which only a palette write advances.
    pub const fn palette_version(&self) -> u64 {
        self.palette_version
    }

    /// Whether two grids hold one palette between them: a grid and its
    /// clones or the pieces cut from it, until one of them writes its palette.
    /// Grids that share a palette and have the same palette version have the
    /// same materials, so what was derived from the palette of one holds for
    /// the other.
    pub fn shares_palette(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.palette, &other.palette)
    }

    /// The pose version.
    pub const fn transform_version(&self) -> u64 {
        self.transform_version
    }

    /// Copies the voxels of a group of runs into a grid of the group's own
    /// bounds with an identity pose, which shares the palette of this grid
    /// and has its palette version.
    pub(crate) fn extract(&self, runs: &[Run], min: Coord, max: Coord) -> Self {
        let dims = Dims {
            x: max.x - min.x + 1,
            y: max.y - min.y + 1,
            z: max.z - min.z + 1,
        };
        let width = dims.x as usize;
        let height = dims.y as usize;
        let mut voxels = vec![0; dims.volume()];
        for run in runs {
            let coord = self.coord_of(run.start);
            let target = (coord.x - min.x) as usize
                + width * ((coord.y - min.y) as usize + height * (coord.z - min.z) as usize);
            if let (Some(cells), Some(source)) = (
                voxels.get_mut(target..target + run.len),
                self.cells.get(run.start..run.start + run.len),
            ) {
                cells.copy_from_slice(source);
            }
        }
        Self {
            dims,
            transform: Transform::IDENTITY,
            present: Present::of(&voxels),
            cells: Arc::new(voxels),
            palette: Arc::clone(&self.palette),
            version: 2,
            palette_version: self.palette_version,
            transform_version: 1,
            edits: EditLog::starting_at(2),
            connected_at: 2,
        }
    }

    /// Whether every voxel of the grid is known to be joined to every other
    /// through faces: the grid is what a fracture kept or cut out, and no
    /// voxel was written since. A fracture of such a grid looks for loose
    /// pieces around the voxels that failed instead of all through the grid.
    pub(crate) const fn is_connected(&self) -> bool {
        self.connected_at == self.version
    }

    /// Notes that every voxel of the grid is joined to every other through
    /// faces, until a voxel is written.
    pub(crate) const fn mark_connected(&mut self) {
        self.connected_at = self.version;
    }

    /// Clears the voxels of `runs` and bumps the version when one was
    /// cleared.
    pub(crate) fn clear_runs(&mut self, runs: &[Run]) {
        let dims = self.dims;
        let mut cleared = Cleared::new(dims);
        let voxels = Arc::make_mut(&mut self.cells);
        for run in runs {
            let Some(cells) = voxels.get_mut(run.start..run.start + run.len) else {
                continue;
            };
            if first_solid(cells).is_none() {
                continue;
            }
            cells.fill(0);
            cleared.absorb(CellBox {
                min: coord_in(dims, run.start),
                max: coord_in(dims, run.start + run.len - 1),
            });
        }
        if !cleared.boxes.is_empty() {
            self.version += 1;
        }
        for cells in cleared.boxes {
            self.edits.record(self.version, cells);
        }
    }
}

#[cfg(test)]
mod tests {
    //! The palette a grid shares and the boxes of cells it remembers writing.

    use super::*;
    use crate::bands::default_material;

    /// An empty grid of the default palette, eight cells a side.
    fn grid() -> Grid {
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let Ok(grid) = Grid::new(Dims { x: 8, y: 8, z: 8 }, Vec3::ZERO, &palette) else {
            panic!("the grid should be valid");
        };
        grid
    }

    /// The box from one corner through another.
    const fn cells(min: [u32; 3], max: [u32; 3]) -> CellBox {
        CellBox {
            min: Coord {
                x: min[0],
                y: min[1],
                z: min[2],
            },
            max: Coord {
                x: max[0],
                y: max[1],
                z: max[2],
            },
        }
    }

    /// A grid made with the palette of another shares it until one of them
    /// writes its palette, which the other does not see.
    #[test]
    fn a_palette_is_shared_until_it_is_written() {
        let source = grid();
        let made = Grid::with_palette_of(Dims { x: 2, y: 2, z: 2 }, Vec3::ZERO, &source);
        let Ok(mut other) = made else {
            panic!("the grid should be valid");
        };
        assert!(other.shares_palette(&source));
        assert_eq!(other.palette_version(), source.palette_version());
        let mut changed = default_material(40);
        changed.density = 1.0;
        other.set_material(40, changed);
        assert!(!other.shares_palette(&source));
        assert_eq!(other.palette()[40].density, 1.0);
        assert_eq!(source.palette()[40], default_material(40));
        assert_eq!(other.palette_version(), source.palette_version() + 1);
    }

    /// The smallest box that holds every box of a list.
    fn around(boxes: &[CellBox]) -> Option<CellBox> {
        boxes.iter().copied().reduce(united)
    }

    /// The cells written since a version are within the boxes the grid gives,
    /// and a write of the palette or of every cell leaves no box.
    #[test]
    fn the_cells_written_since_a_version_are_boxed() {
        let mut grid = grid();
        let start = grid.version();
        assert!(grid.cells_changed_since(start).is_empty());
        assert!(grid.set(Coord { x: 1, y: 2, z: 3 }, 60).is_ok());
        let after_set = grid.version();
        assert!(grid.fill(cells([4, 4, 4], [6, 5, 4]), 60).is_ok());
        assert_eq!(
            grid.cells_changed_since(start),
            [cells([1, 2, 3], [1, 2, 3]), cells([4, 4, 4], [6, 5, 4])]
        );
        assert_eq!(
            grid.cells_changed_since(after_set),
            [cells([4, 4, 4], [6, 5, 4])]
        );
        assert!(grid.cells_changed_since(grid.version()).is_empty());

        let before_retain = grid.version();
        let kept = grid.index_of(Coord { x: 1, y: 2, z: 3 });
        grid.retain_cells(|index| index == kept);
        assert_eq!(
            grid.cells_changed_since(before_retain),
            [cells([4, 4, 4], [6, 5, 4])]
        );

        grid.set_material(60, default_material(61));
        assert!(grid.cells_changed_since(start).is_empty());
        let after_palette = grid.version();
        assert!(grid.set(Coord { x: 0, y: 0, z: 0 }, 60).is_ok());
        assert_eq!(
            grid.cells_changed_since(after_palette),
            [cells([0, 0, 0], [0, 0, 0])]
        );
    }

    /// More writes than the grid remembers one by one still lie within the
    /// boxes it gives for a version before them all, and the latest of them
    /// keeps a box of its own.
    #[test]
    fn many_writes_unite_the_oldest_boxes() {
        let mut grid = grid();
        let start = grid.version();
        for x in 0..8 {
            assert!(grid.set(Coord { x, y: x, z: 0 }, 60).is_ok());
            assert!(grid.set(Coord { x, y: 0, z: x }, 60).is_ok());
            assert!(grid.set(Coord { x, y: x, z: x }, 60).is_ok());
        }
        let boxes = grid.cells_changed_since(start);
        assert!(boxes.len() <= EDIT_LOG);
        assert_eq!(around(&boxes), Some(cells([0, 0, 0], [7, 7, 7])));
        assert_eq!(boxes.last(), Some(&cells([7, 7, 7], [7, 7, 7])));
        assert_eq!(
            grid.cells_changed_since(grid.version() - 1),
            [cells([7, 7, 7], [7, 7, 7])]
        );
    }

    /// Clearing runs boxes the cells cleared, and cells cleared far apart
    /// keep boxes of their own.
    #[test]
    fn clearing_runs_boxes_what_was_cleared() {
        let mut grid = grid();
        assert!(grid.fill(cells([0, 0, 0], [7, 0, 0]), 60).is_ok());
        assert!(grid.fill(cells([2, 3, 1], [5, 4, 1]), 60).is_ok());
        assert!(grid.fill(cells([6, 6, 6], [7, 7, 7]), 60).is_ok());
        let before = grid.version();
        let runs: Vec<Run> = [(90, 4), (98, 4), (438, 2), (446, 2), (502, 2), (510, 2)]
            .into_iter()
            .map(|(start, len)| Run { start, len })
            .collect();
        grid.clear_runs(&runs);
        assert_eq!(
            grid.cells_changed_since(before),
            [cells([2, 3, 1], [5, 4, 1]), cells([6, 6, 6], [7, 7, 7])]
        );
        assert_eq!(grid.cells().iter().filter(|cell| **cell != 0).count(), 8);
        assert_eq!(grid.version(), before + 1);
    }
}
