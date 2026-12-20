//! What a grid can carry: whether every part of it finds a way to pass its
//! weight on to what holds it, and the cells to break around the parts that
//! do not.
//!
//! A grid of millions of voxels is far too many unknowns, so the grid is
//! taken as blocks of a few cells a side, the smallest of which no more than
//! [`BLOCK_LIMIT`] hold voxels. A block that holds voxels weighs what they
//! weigh. Where two neighbouring blocks have voxels facing each other across
//! their shared face there is a bond, which passes weight from one block to
//! the other up to the area of those voxels times what their material
//! holds: much when the weight presses down through it, little when it
//! hangs from it or is passed sideways. A block with an anchored voxel is
//! the ground and takes whatever reaches it.
//!
//! A structure stands when all its weight can be routed to the ground
//! through the bonds, none carrying more than it may. That is a maximum
//! flow, found by [`crate::flow`]. When it cannot, the bonds that are full
//! bound the part that has nowhere to put its weight, and that part comes
//! away: the bonds around it are to be severed in the grid, and nothing
//! else is touched. A hole in a wall leaves the wall standing, its weight
//! going round the hole; a building that loses the walls of half its ground
//! floor loses what stood on them, and the rest stands.
//!
//! This is the lower bound of limit analysis with the moments left out: it
//! asks whether some way of carrying the weight exists, not how the weight
//! is shared, so nothing breaks because a stiff path took more than its
//! share, and a structure never unzips bond by bond. What it cannot tell is
//! a part that would tip over or snap by bending while its bonds could
//! still carry its weight in shear.
//!
//! No building a game ships was designed by an engineer, and the strengths
//! of the palette are far below those of real masonry, so a structure is
//! first calibrated on the grid as it was built: where it would not carry
//! [`SAFETY`] times its weight, the bonds that bound the part that would
//! come away are made to carry more, until it does. A structure therefore
//! stands as it was built, with a margin, and comes down when enough of
//! what held it is gone.

use voxel_math::Vec3;

use crate::flow::{self, Joint};
use crate::grid::{CellBox, Coord, Dims, Grid, VOXEL_SIZE_METERS, first_solid};
use crate::spread::{Alone, Spread, gather};

/// The most blocks that hold voxels a grid is taken as: what bounds the
/// work a structure costs, whatever the size of its grid.
pub const BLOCK_LIMIT: usize = 12_000;

/// The cells along a side of a block that a grid may be taken with, smallest
/// first, each a multiple of the first. The last is used for a grid too
/// large for any of them.
const BLOCK_SIZES: [u32; 8] = [4, 8, 12, 16, 24, 32, 48, 64];

/// How many times its weight a structure carries as it was built: what its
/// bonds are taken to hold at the least.
pub const SAFETY: f32 = 2.0;

/// How often the bonds a structure as it was built gives way at are made
/// to carry twice as much before what still is not held is taken to be
/// adrift.
const CALIBRATION_ROUNDS: u32 = 16;

/// Cells between the points the fine drift of a break is set at: what
/// makes the edge a break leaves rough from voxel to voxel.
const RIPPLE_GRAIN: u32 = 8;

/// Cells between the points that set where a break cracks first.
const CRACK_GRAIN: u32 = 10;

/// How far below the middle of its range, in thousandths of it, what sets
/// where a break cracks first may be for a voxel to crack: a little more
/// than half of a break cracks before the rest gives.
const CRACK_LEVEL: i64 = -100;

/// Blocks a job that finds the voxels of a severance goes through.
const SEVER_BLOCKS: usize = 32;

/// The label of a block that is the ground: none of its voxels comes away.
const KEPT: u32 = u32::MAX;

/// The label of a block that holds no voxels: it tells nothing about the
/// voxels beside it.
const AIR: u32 = u32::MAX - 1;

/// The fewest cells along a side of the blocks a loose grid that lands is
/// taken as.
const LANDING_BLOCK: u32 = 16;

/// Metres around the point a load presses at within which the blocks share
/// it: what lies on a structure presses on it with a face, not a point.
const LOAD_SPREAD: f32 = 1.2;

/// The share of its strength a material holds in tension: what is built of
/// stone, brick and plaster bears far less pulled apart than pressed.
const TENSION_FACTOR: f32 = 0.25;

/// How many times its strength a material holds in compression.
const COMPRESSION_FACTOR: f32 = 10.0;

/// The share of its strength a material holds in shear: what a part that
/// juts out hangs on by.
const SHEAR_FACTOR: f32 = 0.12;

/// A strength that stands for one that never fails, in pascals.
const UNBREAKABLE: f32 = 1.0e12;

/// Metres around a block within which a point the grid rests on anchors the
/// block.
const SUPPORT_REACH: f32 = 0.15;

/// Metres along a side of the chunks a part that comes loose is broken
/// into. What has lost its footing does not come down in one piece: a
/// building that did would be one rigid body of millions of voxels.
const CHUNK_METERS: f32 = 7.2;

/// Blocks a part that comes loose has to hold to be broken into chunks.
const CHUNK_LEAST: usize = 12;

/// How a grid is held and which way its weight pulls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    /// The layer at or below which a voxel is anchored; negative for none.
    pub below: i32,
    /// Whether a voxel on one of the four vertical faces of the grid is
    /// anchored as well.
    pub sides: bool,
    /// The acceleration of gravity in the frame of the grid, in metres a
    /// second squared.
    pub gravity: Vec3,
}

/// A block of the grid that holds voxels.
#[derive(Clone, Copy, Debug, Default)]
struct Node {
    /// Voxels in the block.
    solid: u32,
    /// Their mass in kilograms.
    mass: f64,

    /// Whether one of them is anchored.
    fixed: bool,
    /// Whether the block was not held in the grid as it was built: it is
    /// something set down loose in the grid, and weighs on nothing.
    adrift: bool,
}

/// The voxels of two neighbouring blocks that face each other across the
/// face the blocks share.
#[derive(Clone, Copy, Debug, Default)]
struct Bond {
    /// Pairs of voxels across the face; zero for no bond.
    pairs: u32,
    /// The mean strength of the pairs, each as weak as its weaker voxel, in
    /// pascals.
    strength: f32,
    /// How many times what its material holds the bond carries: what it
    /// took for the grid to stand as it was built, and one where the
    /// material was enough.
    boost: f32,
    /// Whether the bond broke and its voxels are yet to leave the grid.
    broken: bool,
}

/// A hash of a point of a lattice and a seed.
fn scatter(at: [u32; 3], seed: u64) -> u64 {
    let mixed = u64::from(at[0]).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ u64::from(at[1]).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ u64::from(at[2]).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ seed;
    let mixed = (mixed ^ (mixed >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed ^ (mixed >> 32)
}

/// How far, in cells along each axis, a break drifts from where the blocks
/// would put it, over a box of cells: a vector set by a hash at every point
/// of a lattice and blended in between, so that it changes smoothly from
/// cell to cell and is the same for the same cell whoever asks.
struct Drift {
    /// Cells between the points of the lattice.
    every: u32,
    /// The most cells the drift comes to along an axis.
    reach: i64,
    /// The first point of the lattice kept, along each axis.
    first: [u32; 3],
    /// Points kept along each axis.
    count: [usize; 3],
    /// The vector at every point kept, x fastest, each part between minus
    /// and plus `0x8000`.
    corners: Vec<[i32; 3]>,
}

impl Drift {
    /// The drift over the cells from `low` to `high`, both included.
    fn over(low: [u32; 3], high: [u32; 3], every: u32, reach: u32, seed: u64) -> Self {
        let every = every.max(1);
        let first = low.map(|cell| cell / every);
        let count = [0, 1, 2].map(|axis| (high[axis] / every + 2 - first[axis]) as usize);
        let mut corners = Vec::new();
        if reach > 0 {
            corners.reserve(count[0] * count[1] * count[2]);
            for z in 0..count[2] as u32 {
                for y in 0..count[1] as u32 {
                    for x in 0..count[0] as u32 {
                        let hash = scatter([first[0] + x, first[1] + y, first[2] + z], seed);
                        corners.push(
                            [0, 16, 32].map(|shift| ((hash >> shift) & 0xFFFF) as i32 - 0x8000),
                        );
                    }
                }
            }
        }
        Self {
            every,
            reach: i64::from(reach),
            first,
            count,
            corners,
        }
    }

    /// The drift at a cell of the box, in cells along each axis.
    fn at(&self, cell: [u32; 3]) -> [i64; 3] {
        if self.corners.is_empty() {
            return [0; 3];
        }
        let every = i64::from(self.every);
        let base = [0, 1, 2].map(|axis| (cell[axis] / self.every - self.first[axis]) as usize);
        let part = cell.map(|along| i64::from(along % self.every));
        let mut sum = [0_i64; 3];
        for corner in 0..8_usize {
            let step = [corner & 1, (corner >> 1) & 1, corner >> 2];
            let weight: i64 = (0..3)
                .map(|axis| {
                    if step[axis] == 1 {
                        part[axis]
                    } else {
                        every - part[axis]
                    }
                })
                .product();
            let index = base[0]
                + step[0]
                + self.count[0] * (base[1] + step[1] + self.count[1] * (base[2] + step[2]));
            let Some(vector) = self.corners.get(index) else {
                continue;
            };
            for axis in 0..3 {
                sum[axis] += weight * i64::from(vector[axis]);
            }
        }
        let scale = every * every * every * 0x8000;
        sum.map(|along| (along * self.reach + scale / 2).div_euclid(scale))
    }
}

/// The parts of a structure that are not held, to be severed in the grid:
/// which part every block is of, and how far the breaks between the parts
/// drift from the faces of the blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Severance {
    /// Cells along a side of a block.
    block: u32,
    /// Blocks along each axis.
    blocks: [u32; 3],
    /// The part every block is of, x fastest, then y, then z: zero for what
    /// is held, [`KEPT`] for the ground, [`AIR`] for a block without
    /// voxels, and otherwise the number of the chunk that comes away.
    labels: Vec<u32>,
    /// The first and the last block that comes away, along each axis.
    span: [[u32; 3]; 2],
    /// The most cells the breaks sway from the faces of the blocks in long
    /// waves; none for breaks that are flat.
    sway: u32,
    /// Whether only the cracks a break starts with are severed: patches of
    /// it, between which the parts still hang together.
    cracks: bool,
}

impl Severance {
    /// The cracks this severance starts with: the same breaks, of which
    /// [`Severance::cells`] then names only patches, so that the parts
    /// show where they are about to come apart and still hang together.
    #[must_use]
    pub fn cracks(&self) -> Self {
        Self {
            cracks: true,
            ..self.clone()
        }
    }

    /// The index of a block.
    const fn node_at(&self, block: [u32; 3]) -> usize {
        block[0] as usize
            + self.blocks[0] as usize
                * (block[1] as usize + self.blocks[1] as usize * block[2] as usize)
    }

    /// The label of a block, with the ground and the air as what is held.
    fn held_or_part(&self, block: [u32; 3]) -> u32 {
        match self.labels.get(self.node_at(block)).copied().unwrap_or(0) {
            KEPT | AIR => 0,
            part => part,
        }
    }

    /// Cells between the points the long waves of the breaks are set at.
    fn sway_grain(&self) -> u32 {
        (self.sway * 4).max(16)
    }

    /// The most cells the breaks drift from voxel to voxel beside their
    /// long waves.
    fn ripple(&self) -> u32 {
        if self.sway == 0 {
            0
        } else {
            (self.block / 4).min(2)
        }
    }

    /// The part a voxel is of: that of the block the voxel lies in once it
    /// is moved by the drift of the breaks, so that the parts meet along
    /// surfaces that wander off the faces of the blocks. A voxel of the
    /// ground is held wherever it is moved to, a voxel moved into the
    /// ground is held, and one moved into a block without voxels is of the
    /// part of its own block.
    fn part_of(&self, cell: [u32; 3], dims: [u32; 3], drifts: &[Drift; 2]) -> u32 {
        let own = self
            .labels
            .get(self.node_at(cell.map(|along| along / self.block)))
            .copied()
            .unwrap_or(0);
        if own == KEPT || own == AIR {
            return 0;
        }
        let (sway, ripple) = (drifts[0].at(cell), drifts[1].at(cell));
        let moved = [0, 1, 2].map(|axis| {
            let along = i64::from(cell[axis]) + sway[axis] + ripple[axis];
            along.clamp(0, i64::from(dims[axis]) - 1) as u32 / self.block
        });
        match self.labels.get(self.node_at(moved)).copied().unwrap_or(0) {
            AIR => own,
            KEPT => 0,
            part => part,
        }
    }

    /// Whether a block or one of the blocks around it, corners included, is
    /// of another part than `own`: only then can a break run through it.
    fn bounds_a_part(&self, block: [u32; 3], own: u32) -> bool {
        let low = block.map(|along| along.saturating_sub(1));
        let high = [0, 1, 2].map(|axis| (block[axis] + 1).min(self.blocks[axis] - 1));
        (low[2]..=high[2]).any(|z| {
            (low[1]..=high[1]).any(|y| {
                (low[0]..=high[0]).any(|x| {
                    let label = self
                        .labels
                        .get(self.node_at([x, y, z]))
                        .copied()
                        .unwrap_or(0);
                    label != AIR && self.held_or_part([x, y, z]) != own
                })
            })
        })
    }

    /// Appends the voxels of `grid` that sever the parts from what is held
    /// and from each other to `parted`.
    ///
    /// Every voxel is of one part, as [`Severance::part_of`] tells. Where
    /// two voxels of different parts touch by a face, the one of the part
    /// with the higher number is parted: a layer one voxel thick all along
    /// the surfaces the parts meet at, and nothing else. No voxel of what
    /// is held is parted, and no two voxels of different parts stay joined.
    /// The surfaces are the faces of the blocks moved by up to a block, in
    /// waves a few blocks long with a finer roughness on top, so the edge a
    /// break leaves on a wall or a roof is no straight line and no stair of
    /// blocks. Only the blocks a break can run through are gone through. Of
    /// the cracks of a severance only the voxels in patches of about
    /// [`CRACK_GRAIN`] cells are parted, a little more than half of them.
    pub fn cells(&self, grid: &Grid, parted: &mut Vec<Coord>) {
        self.cells_on(grid, &Alone, parted);
    }

    /// Appends what [`Severance::cells`] appends, with the blocks gone
    /// through as jobs of `spread`; what is appended is the same whatever
    /// the spread.
    pub fn cells_on(&self, grid: &Grid, spread: &dyn Spread, parted: &mut Vec<Coord>) {
        let dims = [grid.dims().x, grid.dims().y, grid.dims().z];
        if self.block == 0 || dims.map(|cells| cells.div_ceil(self.block)) != self.blocks {
            return;
        }
        let cells = grid.cells();
        let from = self.span[0].map(|along| along.saturating_sub(1));
        let to = [0, 1, 2].map(|axis| (self.span[1][axis] + 1).min(self.blocks[axis] - 1));
        let mut broken: Vec<[u32; 3]> = Vec::new();
        for bz in from[2]..=to[2] {
            for by in from[1]..=to[1] {
                for bx in from[0]..=to[0] {
                    let block = [bx, by, bz];
                    let label = self.labels.get(self.node_at(block)).copied().unwrap_or(0);
                    if label != AIR && self.bounds_a_part(block, self.held_or_part(block)) {
                        broken.push(block);
                    }
                }
            }
        }
        let shares = gather(spread, broken.len().div_ceil(SEVER_BLOCKS), |share| {
            let mut found: Vec<u32> = Vec::new();
            let mut cut = Vec::new();
            for &block in broken.iter().skip(share * SEVER_BLOCKS).take(SEVER_BLOCKS) {
                self.block_cells(grid, cells, dims, block, &mut found, &mut cut);
            }
            cut
        });
        for share in shares {
            parted.extend(share);
        }
    }

    /// Appends the voxels of one block that [`Severance::cells`] parts.
    /// `found` is room for the parts of the voxels of the block and of the
    /// layer of cells around it.
    fn block_cells(
        &self,
        grid: &Grid,
        cells: &[u8],
        dims: [u32; 3],
        block: [u32; 3],
        found: &mut Vec<u32>,
        parted: &mut Vec<Coord>,
    ) {
        let first = block.map(|along| along * self.block);
        let end = [0, 1, 2].map(|axis| (first[axis] + self.block).min(dims[axis]));
        let low = first.map(|along| along.saturating_sub(1));
        let high = [0, 1, 2].map(|axis| end[axis].min(dims[axis] - 1));
        let wide = [0, 1, 2].map(|axis| (high[axis] - low[axis] + 1) as usize);
        let drifts = [
            Drift::over(low, high, self.sway_grain(), self.sway, 0x5EED_0001),
            Drift::over(low, high, RIPPLE_GRAIN, self.ripple(), 0x5EED_0002),
        ];
        let reach = if self.cracks { 1000 } else { 0 };
        let crack = Drift::over(low, high, CRACK_GRAIN, reach, 0x5EED_0003);
        let place = |cell: [u32; 3]| {
            (cell[0] - low[0]) as usize
                + wide[0] * ((cell[1] - low[1]) as usize + wide[1] * (cell[2] - low[2]) as usize)
        };
        found.clear();
        found.resize(wide[0] * wide[1] * wide[2], u32::MAX);
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                let start = grid.index_of(Coord { x: low[0], y, z });
                let Some(row) = cells.get(start..start + wide[0]) else {
                    continue;
                };
                for (x, _) in (low[0]..).zip(row).filter(|(_, id)| **id != 0) {
                    found[place([x, y, z])] = self.part_of([x, y, z], dims, &drifts);
                }
            }
        }
        for z in first[2]..end[2] {
            for y in first[1]..end[1] {
                for x in first[0]..end[0] {
                    let cell = [x, y, z];
                    let part = found[place(cell)];
                    if part == u32::MAX || part == 0 {
                        continue;
                    }
                    let lower = (0..3).any(|axis| {
                        let mut beside = cell;
                        let down = cell[axis] > low[axis] && {
                            beside[axis] = cell[axis] - 1;
                            found[place(beside)] < part
                        };
                        down || (cell[axis] < high[axis] && {
                            beside[axis] = cell[axis] + 1;
                            found[place(beside)] < part
                        })
                    });
                    if lower && (!self.cracks || crack.at(cell)[0] > CRACK_LEVEL) {
                        parted.push(Coord { x, y, z });
                    }
                }
            }
        }
    }
}

/// What working on a structure came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settling {
    /// The structure holds as it is.
    Settled,
    /// The structure is still being measured as it was built: work on.
    Working,
    /// Parts of the structure are not held: what is to be severed in the
    /// grid for them to come away.
    Broken(Severance),
}

/// How large a structure is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    /// Cells along a side of a block.
    pub block: u32,
    /// Blocks that hold voxels.
    pub nodes: usize,
    /// Bonds between them.
    pub bonds: usize,
}

/// The blocks and bonds of one grid and what the bonds carry.
#[derive(Clone, Debug)]
pub struct Structure {
    /// How the grid is held.
    hold: Hold,
    /// The grid as it was built, until the structure has read it.
    built: Option<Grid>,
    /// Whether the size of the blocks is settled; until then the first
    /// grid read settles it.
    sized: bool,
    /// The extent of the grid the structure is of, in cells.
    dims: Dims,
    /// Blocks along each axis.
    blocks: [u32; 3],
    /// Cells along a side of a block.
    block: u32,
    /// The content version of the grid the structure is of; none before
    /// the first.
    version: Option<u64>,
    /// The blocks, x fastest, then y, then z.
    nodes: Vec<Node>,
    /// The bonds of each block to its neighbours up x, y and z: three a
    /// block.
    bonds: Vec<Bond>,
    /// Whether the bonds carry what it takes for the structure to stand as
    /// it was built.
    calibrated: bool,
    /// How often the bonds were made to carry more so far.
    rounds: u32,
    /// Where the grid rests on something, in its own frame, in metres: a
    /// block that holds one of these points, or lies within
    /// [`SUPPORT_REACH`] of it, is anchored.
    supports: Vec<Vec3>,
    /// What presses on the grid beside its own weight.
    loads: Vec<Load>,
    /// Whether the grid is a loose one that lands: it is taken as blocks of
    /// no less than [`LANDING_BLOCK`] cells and breaks one voxel thin, so
    /// that what breaks off it is pieces and not dust.
    landing: bool,
}

/// A force that presses on a grid at a point, as of what rests on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    /// Where the force acts, in the frame of the grid, in metres.
    pub at: Vec3,
    /// The force in the frame of the grid, in newtons.
    pub force: Vec3,
}

impl Structure {
    /// The structure of a grid as it is built, held as `hold` says. Nothing
    /// is worked out until [`Structure::settle`] is called, which first
    /// takes the grid as the smallest blocks of which no more than
    /// [`BLOCK_LIMIT`] hold voxels.
    pub fn new(grid: &Grid, hold: Hold) -> Self {
        let mut made = Self::of_blocks(grid, hold, BLOCK_SIZES[0]);
        made.sized = false;
        made
    }

    /// The structure of a grid that rests on the points `supports` of its
    /// own frame and nothing else, under `gravity`, which may be more than
    /// that of the world for a grid that is being stopped. The grid is not
    /// measured as it was built: a bond may carry what its material holds.
    /// It is the grid [`Structure::settle`] is handed that is read.
    pub fn resting(grid: &Grid, gravity: Vec3, supports: Vec<Vec3>) -> Self {
        let hold = Hold {
            below: -1,
            sides: false,
            gravity,
        };
        let mut made = Self::new(grid, hold);
        made.built = None;
        made.calibrated = true;
        made.supports = supports;
        made.landing = true;
        made
    }

    /// Sets what presses on the grid beside its own weight.
    pub fn set_loads(&mut self, loads: Vec<Load>) {
        self.loads = loads;
    }

    /// The structure of a grid as it is built, of blocks of `block` cells a
    /// side.
    fn of_blocks(grid: &Grid, hold: Hold, block: u32) -> Self {
        let dims = grid.dims();
        let along = |block: u32| [dims.x, dims.y, dims.z].map(|cells| cells.div_ceil(block));
        Self {
            sized: true,
            hold,
            built: Some(grid.clone()),
            dims,
            block,
            blocks: along(block),
            version: None,
            nodes: Vec::new(),
            bonds: Vec::new(),
            calibrated: false,
            rounds: 0,
            supports: Vec::new(),
            landing: false,
            loads: Vec::new(),
        }
    }

    /// How large the structure is.
    pub fn size(&self) -> Size {
        Size {
            block: self.block,
            nodes: self.nodes.iter().filter(|node| node.solid > 0).count(),
            bonds: self.bonds.iter().filter(|bond| bond.pairs > 0).count(),
        }
    }

    /// Whether the structure has been measured as it was built.
    pub const fn calibrated(&self) -> bool {
        self.calibrated
    }

    /// Works on the structure and tells what it came to.
    ///
    /// `grid` is the grid as it is now: the one the structure was made of,
    /// with whatever was broken out of it since. It is read where it
    /// changed and let go at once, so that its voxels are shared no longer
    /// than reading them takes. A structure that is not calibrated yet
    /// reads the grid it was made of instead and tells that it is working
    /// until it is, whatever `grid` holds: the first call reads that grid,
    /// which is every voxel of it, and each call after it takes one step of
    /// [`Structure::calibrate`].
    ///
    /// A calibrated structure is judged once a call: the blocks that cannot
    /// pass all their weight on to the ground are not held, and what severs
    /// them is returned, once, to be applied with [`Severance::cells`];
    /// they weigh on nothing from then on. A structure with nothing
    /// anchored is held by nothing and judged by nothing. What is found
    /// follows from the grids alone.
    pub fn settle(&mut self, grid: Grid) -> Settling {
        if grid.dims() != self.dims {
            return Settling::Settled;
        }
        let followed = self.calibrated;
        let first = !self.sized;
        if followed {
            self.follow(&grid);
        } else if let Some(built) = self.built.take() {
            self.follow(&built);
        }
        drop(grid);
        if first {
            return Settling::Working;
        }
        if !self.calibrated {
            self.calibrate();
            return Settling::Working;
        }
        if !self.nodes.iter().any(|node| node.fixed && node.solid > 0) {
            return Settling::Settled;
        }
        let unheld = self.unheld(1.0);
        let loose: Vec<bool> = (0..self.nodes.len())
            .map(|node| unheld[node] && self.nodes[node].solid > 0)
            .collect();
        self.sever(&loose)
            .map_or(Settling::Settled, Settling::Broken)
    }

    /// The index of a block.
    const fn node_at(&self, block: [u32; 3]) -> usize {
        block[0] as usize
            + self.blocks[0] as usize
                * (block[1] as usize + self.blocks[1] as usize * block[2] as usize)
    }

    /// The block of an index.
    const fn block_of(&self, node: usize) -> [u32; 3] {
        let across = self.blocks[0] as usize;
        let up = self.blocks[1] as usize;
        [
            (node % across) as u32,
            (node / across % up) as u32,
            (node / (across * up)) as u32,
        ]
    }

    /// Brings the structure up to date with a grid: builds it the first
    /// time, and afterwards reads again the blocks around the cells written
    /// since the version it is of, or every block when the grid no longer
    /// knows which those are.
    fn follow(&mut self, grid: &Grid) {
        if self.version == Some(grid.version()) {
            return;
        }
        if !self.sized {
            self.sized = true;
            self.size_blocks(grid);
            self.version = Some(grid.version());
            return;
        }
        let count = self.blocks.iter().map(|&along| along as usize).product();
        let changed = match self.version {
            Some(version) if self.nodes.len() == count => grid.cells_changed_since(version),
            _ => Vec::new(),
        };
        if changed.is_empty() {
            self.nodes.resize(count, Node::default());
            self.bonds.resize(count * 3, Bond::default());
            let whole = CellBox {
                min: Coord { x: 0, y: 0, z: 0 },
                max: Coord {
                    x: self.dims.x - 1,
                    y: self.dims.y - 1,
                    z: self.dims.z - 1,
                },
            };
            self.read(grid, whole);
        } else {
            for cells in changed {
                self.read(grid, cells);
            }
        }
        self.version = Some(grid.version());
    }

    /// Takes the grid as blocks of the first size of [`BLOCK_SIZES`] of
    /// which no more than [`BLOCK_LIMIT`] hold voxels, or the largest, and
    /// reads it.
    ///
    /// The voxels are gone through once to see which blocks of the smallest
    /// size hold any; every other size is a multiple of that one, so how
    /// many of its blocks hold voxels follows from those.
    fn size_blocks(&mut self, grid: &Grid) {
        let dims = [self.dims.x, self.dims.y, self.dims.z];
        let fine = BLOCK_SIZES[0];
        let across = dims.map(|cells| cells.div_ceil(fine) as usize);
        let mut holding = vec![false; across[0] * across[1] * across[2]];
        let cells = grid.cells();
        for z in 0..dims[2] {
            for y in 0..dims[1] {
                let start = grid.index_of(Coord { x: 0, y, z });
                let Some(row) = cells.get(start..start + dims[0] as usize) else {
                    continue;
                };
                let line = across[0] * ((y / fine) as usize + across[1] * (z / fine) as usize);
                let mut from = 0;
                while let Some(found) = row.get(from..).and_then(first_solid) {
                    let block = (from + found) / fine as usize;
                    holding[line + block] = true;
                    from = (block + 1) * fine as usize;
                }
            }
        }
        let mut chosen = BLOCK_SIZES[BLOCK_SIZES.len() - 1];
        let least = if self.landing { LANDING_BLOCK } else { 0 };
        for block in BLOCK_SIZES.into_iter().filter(|&block| block >= least) {
            let times = (block / fine) as usize;
            let coarse = across.map(|count| count.div_ceil(times));
            let mut seen = vec![false; coarse[0] * coarse[1] * coarse[2]];
            let mut held = 0_usize;
            for (index, _) in holding.iter().enumerate().filter(|(_, holds)| **holds) {
                let at = [
                    index % across[0],
                    index / across[0] % across[1],
                    index / (across[0] * across[1]),
                ]
                .map(|part| part / times);
                let place = at[0] + coarse[0] * (at[1] + coarse[1] * at[2]);
                if !seen[place] {
                    seen[place] = true;
                    held += 1;
                }
            }
            if held <= BLOCK_LIMIT {
                chosen = block;
                break;
            }
        }
        self.block = chosen;
        self.blocks = dims.map(|cells| cells.div_ceil(chosen));
        let count: usize = self.blocks.iter().map(|&along| along as usize).product();
        self.nodes.clear();
        self.nodes.resize(count, Node::default());
        for z in 0..self.blocks[2] {
            for y in 0..self.blocks[1] {
                for x in 0..self.blocks[0] {
                    let node = self.node_at([x, y, z]);
                    self.nodes[node] = self.read_node(grid, [x, y, z]);
                }
            }
        }
        let count = self.nodes.len();
        self.bonds.clear();
        self.bonds.resize(count * 3, Bond::default());
        for z in 0..self.blocks[2] {
            for y in 0..self.blocks[1] {
                for x in 0..self.blocks[0] {
                    let node = self.node_at([x, y, z]);
                    if self.nodes[node].solid == 0 {
                        continue;
                    }
                    for axis in 0..3 {
                        self.bonds[node * 3 + axis] = self.read_bond(grid, [x, y, z], axis);
                    }
                }
            }
        }
    }

    /// Reads again every block a box of cells touches, and the bonds of
    /// those blocks and of the blocks just below them on each axis. A block
    /// that still holds voxels stays adrift if it was, and a bond that
    /// still has pairs stays broken, and carries what it was made to carry,
    /// if it did.
    fn read(&mut self, grid: &Grid, cells: CellBox) {
        let low = [cells.min.x, cells.min.y, cells.min.z].map(|cell| cell / self.block);
        let high = [cells.max.x, cells.max.y, cells.max.z]
            .map(|cell| cell / self.block)
            .iter()
            .zip(self.blocks)
            .map(|(&block, along)| block.min(along - 1))
            .collect::<Vec<u32>>();
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    let node = self.node_at([x, y, z]);
                    let found = self.read_node(grid, [x, y, z]);
                    let adrift = self.nodes[node].adrift && found.solid > 0;
                    self.nodes[node] = found;
                    self.nodes[node].adrift = adrift;
                }
            }
        }
        for z in low[2].saturating_sub(1)..=high[2] {
            for y in low[1].saturating_sub(1)..=high[1] {
                for x in low[0].saturating_sub(1)..=high[0] {
                    for axis in 0..3 {
                        let index = self.node_at([x, y, z]) * 3 + axis;
                        let found = self.read_bond(grid, [x, y, z], axis);
                        let was = self.bonds[index];
                        self.bonds[index] = found;
                        if found.pairs > 0 && was.pairs > 0 {
                            self.bonds[index].broken = was.broken;
                            self.bonds[index].boost = was.boost;
                        }
                    }
                }
            }
        }
    }

    /// The first and one past the last cell of a block along each axis.
    fn cells_of(&self, block: [u32; 3]) -> ([u32; 3], [u32; 3]) {
        let first = block.map(|at| at * self.block);
        let dims = [self.dims.x, self.dims.y, self.dims.z];
        let end = [0, 1, 2].map(|axis| (first[axis] + self.block).min(dims[axis]));
        (first, end)
    }

    /// Reads the voxels of a block: how many, their mass and whether one of
    /// them is anchored.
    fn read_node(&self, grid: &Grid, block: [u32; 3]) -> Node {
        let (first, end) = self.cells_of(block);
        let size = f64::from(VOXEL_SIZE_METERS);
        let cells = grid.cells();
        let palette = grid.palette();
        let mut node = Node::default();
        for z in first[2]..end[2] {
            for y in first[1]..end[1] {
                let start = grid.index_of(Coord { x: first[0], y, z });
                let Some(row) = cells.get(start..start + (end[0] - first[0]) as usize) else {
                    continue;
                };
                let low = i64::from(y) <= i64::from(self.hold.below);
                let edge = self.hold.sides && (z == 0 || z + 1 == self.dims.z);
                let mut from = 0;
                while let Some(found) = row.get(from..).and_then(first_solid) {
                    let within = from + found;
                    from = within + 1;
                    let x = first[0] + within as u32;
                    let id = row[within];
                    let mass = palette
                        .get(usize::from(id))
                        .map_or(0.0, |material| f64::from(material.density))
                        * size
                        * size
                        * size;
                    node.solid += 1;
                    node.mass += mass;
                    node.fixed |=
                        low || edge || (self.hold.sides && (x == 0 || x + 1 == self.dims.x));
                }
            }
        }
        if node.solid > 0 {
            let low = first.map(|cell| cell as f32 * VOXEL_SIZE_METERS - SUPPORT_REACH);
            let high = end.map(|cell| cell as f32 * VOXEL_SIZE_METERS + SUPPORT_REACH);
            node.fixed |= self.supports.iter().any(|point| {
                let at = [point.x, point.y, point.z];
                (0..3).all(|axis| at[axis] >= low[axis] && at[axis] <= high[axis])
            });
        }
        node
    }

    /// Reads the bond of a block to its neighbour up an axis: the voxels of
    /// the last layer of the block that have a voxel of the neighbour beside
    /// them.
    fn read_bond(&self, grid: &Grid, block: [u32; 3], axis: usize) -> Bond {
        let mut bond = Bond::default();
        if block[axis] + 1 >= self.blocks[axis] {
            return bond;
        }
        let (first, end) = self.cells_of(block);

        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let layer = end[axis] - 1;
        let cells = grid.cells();
        let palette = grid.palette();
        let strength_of = |id: u8| {
            palette
                .get(usize::from(id))
                .map_or(UNBREAKABLE, |material| material.strength.min(UNBREAKABLE))
        };
        let mut pairs = 0_u32;
        let mut strength = 0.0_f64;
        for b in first[v]..end[v] {
            for a in first[u]..end[u] {
                let mut at = [0_u32; 3];
                at[axis] = layer;
                at[u] = a;
                at[v] = b;
                let near = cells
                    .get(grid.index_of(Coord {
                        x: at[0],
                        y: at[1],
                        z: at[2],
                    }))
                    .copied()
                    .unwrap_or(0);
                at[axis] = layer + 1;
                let far = cells
                    .get(grid.index_of(Coord {
                        x: at[0],
                        y: at[1],
                        z: at[2],
                    }))
                    .copied()
                    .unwrap_or(0);
                if near == 0 || far == 0 {
                    continue;
                }
                pairs += 1;
                strength += f64::from(strength_of(near).min(strength_of(far)));
            }
        }
        if pairs == 0 {
            return bond;
        }
        bond.pairs = pairs;
        bond.strength = (strength / f64::from(pairs)) as f32;
        bond.boost = 1.0;
        bond
    }

    /// The blocks beside a block that hold voxels, each with the index of
    /// the bond between the two.
    fn beside(&self, node: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let steps = [
            1,
            self.blocks[0] as usize,
            (self.blocks[0] * self.blocks[1]) as usize,
        ];
        let block = self.block_of(node);
        (0..3).flat_map(move |axis| {
            let up = (block[axis] + 1 < self.blocks[axis])
                .then(|| (node + steps[axis], node * 3 + axis));
            let down =
                (block[axis] > 0).then(|| (node - steps[axis], (node - steps[axis]) * 3 + axis));
            [up, down].into_iter().flatten()
        })
    }

    /// The weight of every block, what carries weight between blocks, and
    /// which blocks are the ground, as [`flow::unheld`] takes them, with
    /// every weight times `press`.
    ///
    /// A block weighs its mass under gravity, and with it the part along
    /// gravity of whatever presses on the structure within [`LOAD_SPREAD`]
    /// of it. A bond carries weight between its two blocks up to the area
    /// of its pairs times what its material holds, times its boost: along
    /// the axis gravity mostly pulls on, pressed on from above up to
    /// [`COMPRESSION_FACTOR`] of the strength and hung from up to
    /// [`TENSION_FACTOR`], and across it up to [`SHEAR_FACTOR`] either
    /// way. Bonds that broke carry nothing.
    fn network(&self, press: f64) -> (Vec<i64>, Vec<bool>, Vec<Joint>) {
        let gravity = [
            self.hold.gravity.x,
            self.hold.gravity.y,
            self.hold.gravity.z,
        ];
        let pull = f64::from(self.hold.gravity.length());
        let down = (0..3)
            .max_by(|&a, &b| gravity[a].abs().total_cmp(&gravity[b].abs()))
            .unwrap_or(1);
        let toward_low = gravity[down] < 0.0;
        let whole = |newtons: f64| newtons.clamp(0.0, 1.0e15) as i64;
        let mut weights: Vec<i64> = self
            .nodes
            .iter()
            .map(|node| {
                if node.adrift {
                    0
                } else {
                    whole(node.mass * pull * press)
                }
            })
            .collect();
        let size = self.block as f32 * VOXEL_SIZE_METERS;
        for pressed in &self.loads {
            let along = if pull > 0.0 {
                f64::from(pressed.force.dot(self.hold.gravity)) / pull
            } else {
                0.0
            };
            let at = [pressed.at.x, pressed.at.y, pressed.at.z];
            let reach = |axis: usize, by: f32| {
                (((at[axis] + by) / size).max(0.0) as u32).min(self.blocks[axis].saturating_sub(1))
            };
            let mut under: Vec<usize> = Vec::new();
            for z in reach(2, -LOAD_SPREAD)..=reach(2, LOAD_SPREAD) {
                for y in reach(1, -LOAD_SPREAD)..=reach(1, LOAD_SPREAD) {
                    for x in reach(0, -LOAD_SPREAD)..=reach(0, LOAD_SPREAD) {
                        let node = self.node_at([x, y, z]);
                        if self.nodes[node].solid > 0 && !self.nodes[node].fixed {
                            under.push(node);
                        }
                    }
                }
            }
            let share = whole(along * press / under.len().max(1) as f64);
            for node in under {
                weights[node] += share;
            }
        }
        let ground: Vec<bool> = self
            .nodes
            .iter()
            .map(|node| node.fixed && node.solid > 0)
            .collect();
        let steps = [
            1,
            self.blocks[0] as usize,
            (self.blocks[0] * self.blocks[1]) as usize,
        ];
        let cell = f64::from(VOXEL_SIZE_METERS);
        let mut joints = Vec::new();
        for (index, bond) in self.bonds.iter().enumerate() {
            if bond.pairs == 0 || bond.broken {
                continue;
            }
            let (low, axis) = (index / 3, index % 3);
            let holds = f64::from(bond.pairs)
                * cell
                * cell
                * f64::from(bond.strength.min(UNBREAKABLE))
                * f64::from(bond.boost.max(1.0));
            let (pressed, hung, sheared) = (
                whole(holds * f64::from(COMPRESSION_FACTOR)),
                whole(holds * f64::from(TENSION_FACTOR)),
                whole(holds * f64::from(SHEAR_FACTOR)),
            );
            let (onward, back) = if axis != down {
                (sheared, sheared)
            } else if toward_low {
                (hung, pressed)
            } else {
                (pressed, hung)
            };
            joints.push(Joint {
                first: low as u32,
                second: (low + steps[axis]) as u32,
                onward,
                back,
            });
        }
        (weights, ground, joints)
    }

    /// Which blocks are not held, with every weight times `press`: those
    /// that cannot be rid of their weight, no way through the bonds carrying
    /// all of it to the ground, and, of a grid that is held in place, those
    /// of the parts that tip, as [`Structure::tipping`] finds them.
    fn unheld(&self, press: f64) -> Vec<bool> {
        let (weights, ground, joints) = self.network(press);
        let mut loose = flow::unheld(&weights, &ground, &joints);
        if !self.landing {
            for node in self.tipping(&weights, &ground, &joints, &loose) {
                loose[node] = true;
            }
        }
        loose
    }

    /// The blocks of the parts that jut out further than what they hang on
    /// by can bear.
    ///
    /// The flow tells whether the weight of a part can be passed on, not
    /// what lever it has. So the blocks that are held, but not by what
    /// stands under them alone, are gathered into parts that hang together:
    /// balconies, floors between walls, a wall above a hole. The weight of
    /// each block of a part, times how far sideways it lies from where the
    /// part is joined to what stands by itself, is the moment the part
    /// turns about that joint with. The joint resists with what its bonds
    /// hold pulled apart, times half its height. A part whose moment is
    /// more than that tips, all of it: a long thin shelf snaps off where a
    /// deep wall of the same length holds.
    fn tipping(
        &self,
        weights: &[i64],
        ground: &[bool],
        joints: &[Joint],
        loose: &[bool],
    ) -> Vec<usize> {
        let gravity = [
            self.hold.gravity.x,
            self.hold.gravity.y,
            self.hold.gravity.z,
        ];
        let down = (0..3)
            .max_by(|&a, &b| gravity[a].abs().total_cmp(&gravity[b].abs()))
            .unwrap_or(1);
        let steps = [
            1,
            self.blocks[0] as usize,
            (self.blocks[0] * self.blocks[1]) as usize,
        ];
        let upright = |joint: &Joint| (joint.second - joint.first) as usize == steps[down];
        let standing: Vec<Joint> = joints.iter().copied().filter(upright).collect();
        let leaning = flow::unheld(weights, ground, &standing);
        let count = self.nodes.len();
        let hangs = |node: usize| leaning[node] && !loose[node] && self.nodes[node].solid > 0;
        let mut beside: Vec<Vec<u32>> = vec![Vec::new(); count];
        for (index, joint) in joints.iter().enumerate() {
            beside[joint.first as usize].push(index as u32);
            beside[joint.second as usize].push(index as u32);
        }
        let side = f64::from(self.block as f32 * VOXEL_SIZE_METERS);
        let pulled = |joint: &Joint| {
            if upright(joint) {
                joint.onward.min(joint.back) as f64
            } else {
                joint.onward as f64 * f64::from(TENSION_FACTOR / SHEAR_FACTOR)
            }
        };
        let mut seen = vec![false; count];
        let mut slot = vec![usize::MAX; count];
        let mut tipped = Vec::new();
        for start in 0..count {
            if seen[start] || !hangs(start) {
                continue;
            }
            seen[start] = true;
            let mut part = vec![start];
            slot[start] = 0;
            let mut next = 0;
            let mut roots: Vec<usize> = Vec::new();
            let (mut holds, mut lowest, mut highest) = (0.0_f64, u32::MAX, 0_u32);
            while let Some(&node) = part.get(next) {
                next += 1;
                let mut rooted = false;
                for &index in &beside[node] {
                    let joint = &joints[index as usize];
                    let other = if joint.first as usize == node {
                        joint.second as usize
                    } else {
                        joint.first as usize
                    };
                    if hangs(other) {
                        if !seen[other] {
                            seen[other] = true;
                            slot[other] = part.len();
                            part.push(other);
                        }
                    } else if !loose[other] {
                        rooted = true;
                        holds += pulled(joint);
                        let level = self.block_of(node)[down];
                        lowest = lowest.min(level);
                        highest = highest.max(level);
                    }
                }
                if rooted {
                    roots.push(node);
                }
            }
            if roots.is_empty() {
                continue;
            }
            let mut far = vec![u32::MAX; part.len()];
            let place = |node: usize| Some(slot[node]).filter(|&at| part.get(at) == Some(&node));
            let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
            for &root in &roots {
                if let Some(at) = place(root) {
                    far[at] = 0;
                    queue.push_back(root);
                }
            }
            let mut moment = 0.0_f64;
            while let Some(node) = queue.pop_front() {
                let Some(at) = place(node) else {
                    continue;
                };
                moment += weights[node] as f64 * (f64::from(far[at]) + 0.5) * side;
                for &index in &beside[node] {
                    let joint = &joints[index as usize];
                    let other = if joint.first as usize == node {
                        joint.second as usize
                    } else {
                        joint.first as usize
                    };
                    let Some(to) = place(other) else {
                        continue;
                    };
                    let further = far[at] + u32::from(!upright(joint));
                    if far[to] == u32::MAX {
                        far[to] = further;
                        if upright(joint) {
                            queue.push_front(other);
                        } else {
                            queue.push_back(other);
                        }
                    }
                }
            }
            let lever = f64::from(highest - lowest + 1) * side * 0.5;
            if moment > holds * lever {
                tipped.extend(part);
            }
        }
        tipped
    }

    /// Takes one step towards making the structure stand as it was built.
    /// While some of it is not held under [`SAFETY`] times its weight, the
    /// bonds between what is held and what is not are made to carry twice
    /// what they did, one such step a call and up to [`CALIBRATION_ROUNDS`]
    /// of them. What is not held even then was set down loose in the grid,
    /// and is adrift: it weighs on nothing from then on. The structure is
    /// calibrated once everything else is held.
    ///
    /// No building a game ships was designed by an engineer, and a fire
    /// escape hangs on its wall by a few voxels. Whatever stands when the
    /// game starts is taken to stand with a margin, and comes down when
    /// enough of what held it is gone.
    fn calibrate(&mut self) {
        let steps = [
            1,
            self.blocks[0] as usize,
            (self.blocks[0] * self.blocks[1]) as usize,
        ];
        let unheld = self.unheld(f64::from(SAFETY));
        if !unheld.iter().any(|loose| *loose) || self.rounds >= CALIBRATION_ROUNDS {
            for (node, loose) in self.nodes.iter_mut().zip(unheld) {
                node.adrift = loose;
            }
            self.calibrated = true;
            return;
        }
        self.rounds += 1;
        for index in 0..self.bonds.len() {
            let (low, axis) = (index / 3, index % 3);
            let high = low + steps[axis];
            if self.bonds[index].pairs > 0
                && unheld.get(low).copied().unwrap_or(false)
                    != unheld.get(high).copied().unwrap_or(false)
            {
                self.bonds[index].boost *= 2.0;
            }
        }
    }

    /// Severs the blocks of `loose` from the rest and, when they are many,
    /// from each other; nothing when none of them is new.
    ///
    /// The blocks of `loose` that hold voxels, are not the ground and were
    /// not severed before come away. [`CHUNK_LEAST`] of them or more are
    /// also broken into chunks of about [`CHUNK_METERS`] across, each the
    /// blocks nearest one of a scatter of points, so that the chunks differ
    /// in size and shape: what loses its footing comes down in pieces, each
    /// of which lands, is crushed and breaks further on its own. Every bond
    /// between two blocks of different parts carries nothing from then on,
    /// and a block that comes away is adrift: what a break that wanders
    /// leaves of it weighs on nothing and is not severed again.
    fn sever(&mut self, loose: &[bool]) -> Option<Severance> {
        let parts: Vec<usize> = (0..self.nodes.len().min(loose.len()))
            .filter(|&node| {
                let found = self.nodes[node];
                loose[node] && found.solid > 0 && !found.fixed && !found.adrift
            })
            .collect();
        let (&lowest, _) = parts.split_first()?;
        let side = self.block as f32 * VOXEL_SIZE_METERS;
        let every = ((CHUNK_METERS / side).round() as u32).max(2);
        let whole = parts.len() >= CHUNK_LEAST;
        let mut labels: Vec<u32> = self
            .nodes
            .iter()
            .map(|node| match (node.solid > 0, node.fixed) {
                (false, _) => AIR,
                (true, true) => KEPT,
                (true, false) => 0,
            })
            .collect();
        let mut chunks = std::collections::BTreeMap::new();
        let mut span = [self.block_of(lowest); 2];
        for &node in &parts {
            let block = self.block_of(node);
            for axis in 0..3 {
                span[0][axis] = span[0][axis].min(block[axis]);
                span[1][axis] = span[1][axis].max(block[axis]);
            }
            labels[node] = if whole {
                let next = chunks.len() as u32 + 1;
                *chunks.entry(chunk_of(block, every)).or_insert(next)
            } else {
                1
            };
        }
        let part = |node: usize| match labels[node] {
            KEPT | AIR => 0,
            part => part,
        };
        for &node in &parts {
            let apart: Vec<usize> = self
                .beside(node)
                .filter(|&(other, _)| part(other) != part(node))
                .map(|(_, bond)| bond)
                .collect();
            for bond in apart {
                self.bonds[bond].broken = true;
            }
            self.nodes[node].adrift = true;
        }
        Some(Severance {
            block: self.block,
            blocks: self.blocks,
            labels,
            span,
            cracks: false,
            sway: if self.landing {
                0
            } else {
                (self.block * 3 / 4).min(12)
            },
        })
    }
}

/// The chunk a block of a part that comes loose is of, with chunks about
/// `every` blocks across: the cell of the lattice of that spacing whose
/// point, set somewhere in the cell by a hash of the cell, lies nearest the
/// block.
fn chunk_of(block: [u32; 3], every: u32) -> [i64; 3] {
    let every = i64::from(every.max(1));
    let at = block.map(i64::from);
    let home = at.map(|along| along.div_euclid(every));
    let mut nearest = (i64::MAX, home);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cell = [home[0] + dx, home[1] + dy, home[2] + dz];
                let mixed = (cell[0] as u64)
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    .wrapping_add((cell[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
                    .wrapping_add((cell[2] as u64).wrapping_mul(0x1656_67B1_9E37_79F9));
                let mixed = (mixed ^ (mixed >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                let mut far = 0;
                for axis in 0..3 {
                    let within =
                        ((mixed >> (16 * axis + 8)) & 0xFFFF) as i64 * every * 2 / 0x1_0000;
                    let point = cell[axis] * every * 2 + within;
                    let off = at[axis] * 2 + 1 - point;
                    far += off * off;
                }
                if far < nearest.0 {
                    nearest = (far, cell);
                }
            }
        }
    }
    nearest.1
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::{MaterialType, default_material, material_band_first};

    /// An empty grid of the default palette.
    fn grid(dims: [u32; 3]) -> Grid {
        let palette: Vec<_> = (0..=255u8).map(default_material).collect();
        let Ok(grid) = Grid::new(
            Dims {
                x: dims[0],
                y: dims[1],
                z: dims[2],
            },
            Vec3::ZERO,
            &palette,
        ) else {
            panic!("the grid should be valid");
        };
        grid
    }

    /// Fills a box of a grid with the first material of a type.
    fn fill(grid: &mut Grid, min: [u32; 3], max: [u32; 3], material: MaterialType) {
        let cells = CellBox {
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
        };
        assert!(grid.fill(cells, material_band_first(material)).is_ok());
    }

    /// Held at the bottom layer, under gravity straight down.
    fn held() -> Hold {
        Hold {
            below: 0,
            sides: false,
            gravity: Vec3::new(0.0, -9.81, 0.0),
        }
    }

    /// Works on a structure until it is settled or broken.
    fn settled(structure: &mut Structure, grid: &Grid) -> Settling {
        for _ in 0..10_000 {
            match structure.settle(grid.clone()) {
                Settling::Working => {}
                done => return done,
            }
        }
        panic!("the structure never settles");
    }

    /// The blocks of a column weigh what its voxels weigh, each bond passes
    /// down ten times what its material holds over its section and up a
    /// quarter of it, and only the foot is the ground.
    #[test]
    fn a_column_is_weighed_and_bonded() {
        let mut column = grid([8, 80, 8]);
        fill(&mut column, [0, 0, 0], [7, 79, 7], MaterialType::Concrete);
        let mut structure = Structure::of_blocks(&column, held(), 8);
        structure.follow(&column);
        let (weights, ground, joints) = structure.network(1.0);
        let block = 2400.0 * 0.8 * 0.8 * 0.8 * 9.81;
        assert_eq!(weights.len(), 10);
        assert!(
            weights
                .iter()
                .all(|&weight| (weight as f64 - block).abs() < 2.0)
        );
        assert_eq!(ground.iter().filter(|ground| **ground).count(), 1);
        assert!(ground[0]);
        assert_eq!(joints.len(), 9);
        let strength =
            f64::from(default_material(material_band_first(MaterialType::Concrete)).strength);
        for joint in joints {
            assert_eq!(joint.second, joint.first + 1);
            assert!((joint.back as f64 - 0.64 * strength * 10.0).abs() < 2.0);
            assert!((joint.onward as f64 - 0.64 * strength * 0.25).abs() < 2.0);
        }
        assert!(structure.unheld(1.0).iter().all(|loose| !loose));
    }

    /// A table as it was built stands whatever its material, and gives way
    /// when all its legs but one at a corner are cut through: what is not
    /// held is severed, once, and the voxels that sever it are voxels of the
    /// table.
    #[test]
    fn a_table_falls_when_most_legs_are_gone() {
        let mut table = grid([48, 32, 48]);
        fill(&mut table, [0, 24, 0], [47, 31, 47], MaterialType::Concrete);
        for x in [0, 20, 40] {
            for z in [0, 20, 40] {
                fill(
                    &mut table,
                    [x, 0, z],
                    [x + 7, 23, z + 7],
                    MaterialType::Plaster,
                );
            }
        }
        let built = table.clone();
        let mut structure = Structure::of_blocks(&built, held(), 8);
        assert_eq!(settled(&mut structure, &table), Settling::Settled);
        for x in [0, 20, 40] {
            for z in [0, 20, 40] {
                if (x, z) != (0, 0) {
                    fill(
                        &mut table,
                        [x, 8, z],
                        [x + 7, 15, z + 7],
                        MaterialType::Empty,
                    );
                }
            }
        }
        let Settling::Broken(severance) = settled(&mut structure, &table) else {
            panic!("one leg at a corner holds the table");
        };
        let mut cells = Vec::new();
        severance.cells(&table, &mut cells);
        assert!(!cells.is_empty());
        assert!(
            cells
                .iter()
                .all(|cell| table.get(*cell).is_ok_and(|id| id != 0))
        );
        for cell in &cells {
            assert!(table.set(*cell, 0).is_ok());
        }
        assert_eq!(settled(&mut structure, &table), Settling::Settled);
    }

    /// Whether the voxel at `to` is joined through faces to the voxel at
    /// `from`.
    fn joined(grid: &Grid, from: Coord, to: Coord) -> bool {
        let mut seen = vec![false; grid.cells().len()];
        let mut queue = vec![from];
        seen[grid.index_of(from)] = true;
        while let Some(at) = queue.pop() {
            if at == to {
                return true;
            }
            let here = [at.x, at.y, at.z];
            for axis in 0..3 {
                for step in [-1_i64, 1] {
                    let mut next = here;
                    let Ok(moved) = u32::try_from(i64::from(here[axis]) + step) else {
                        continue;
                    };
                    next[axis] = moved;
                    let coord = Coord {
                        x: next[0],
                        y: next[1],
                        z: next[2],
                    };
                    if !grid.contains(coord) || grid.get(coord).is_ok_and(|id| id == 0) {
                        continue;
                    }
                    let index = grid.index_of(coord);
                    if !seen[index] {
                        seen[index] = true;
                        queue.push(coord);
                    }
                }
            }
        }
        false
    }

    /// The half of a wall that comes away is parted from the half that
    /// stays by a layer of voxels that does not follow the faces of the
    /// blocks, and nothing of the half that stays is parted from the
    /// ground.
    #[test]
    fn a_severance_parts_what_is_loose_along_a_break_that_wanders() {
        let mut wall = grid([96, 48, 8]);
        fill(&mut wall, [0, 0, 0], [95, 47, 7], MaterialType::Brick);
        let mut structure = Structure::of_blocks(&wall, held(), 8);
        structure.follow(&wall);
        let loose: Vec<bool> = (0..structure.nodes.len())
            .map(|node| structure.block_of(node)[0] >= 6 && structure.block_of(node)[1] > 0)
            .collect();
        let Some(severance) = structure.sever(&loose) else {
            panic!("half the wall comes away");
        };
        let mut cells = Vec::new();
        severance.cells(&wall, &mut cells);
        let side: std::collections::BTreeSet<u32> = cells
            .iter()
            .filter(|cell| cell.y >= 24 && cell.x <= 56)
            .map(|cell| cell.x)
            .collect();
        assert!(side.len() > 2, "the break is flat: {side:?}");
        assert!(side.iter().all(|x| *x >= 40), "{side:?}");
        assert!(cells.iter().all(|cell| cell.y >= 8));
        assert!(cells.len() < 8 * 48 * 8, "{} voxels parted", cells.len());
        for cell in &cells {
            assert!(wall.set(*cell, 0).is_ok());
        }
        let foot = Coord { x: 0, y: 0, z: 0 };
        assert!(joined(&wall, foot, Coord { x: 0, y: 47, z: 0 }));
        assert!(joined(&wall, foot, Coord { x: 95, y: 0, z: 0 }));
        assert!(!joined(&wall, foot, Coord { x: 95, y: 47, z: 0 }));
    }

    /// A fracture of what severs the top of a table from its legs finds the
    /// top loose, whether or not the table was known to be in one piece.
    #[test]
    fn the_fracture_of_severed_legs_frees_the_top() {
        for connected in [false, true] {
            let mut table = grid([48, 40, 48]);
            fill(&mut table, [0, 32, 0], [47, 39, 47], MaterialType::Concrete);
            fill(&mut table, [0, 0, 0], [7, 31, 7], MaterialType::Plaster);
            fill(&mut table, [20, 0, 0], [27, 31, 7], MaterialType::Plaster);
            if connected {
                table.mark_connected();
            }
            let mut structure = Structure::of_blocks(&table, held(), 16);
            structure.follow(&table);
            let loose: Vec<bool> = (0..structure.nodes.len())
                .map(|node| structure.block_of(node)[1] > 0)
                .collect();
            let Some(severance) = structure.sever(&loose) else {
                panic!("the top comes away");
            };
            let mut damage = crate::damage::Damage::new(&table);
            damage.add_severance(severance);
            damage.sever(&table, &Alone);
            let Some(fracture) =
                crate::fracture::Fracture::analyze(&table, &damage, 0, false, false)
            else {
                panic!("the severance fails voxels");
            };
            let solid = fracture.groups(crate::fracture::Group::Solid);
            let Some(top) = solid.iter().max_by_key(|group| group.len()) else {
                panic!("there is a group");
            };
            assert!(top.len() >= 48 * 48 * 8, "connected {connected}");
            assert!(
                !top.anchored(),
                "connected {connected}: the top hangs on nothing"
            );
        }
    }

    /// What hangs on by less than its material would hold stands all the
    /// same as long as it is as it was built, and comes away when most of
    /// what it hung on by is gone.
    #[test]
    fn what_was_built_weak_stands_until_it_is_weakened() {
        let mut wall = grid([32, 32, 8]);
        fill(&mut wall, [0, 0, 0], [7, 31, 7], MaterialType::Plaster);
        fill(&mut wall, [16, 16, 0], [31, 31, 7], MaterialType::Concrete);
        fill(&mut wall, [8, 20, 0], [15, 21, 7], MaterialType::Plaster);
        let mut structure = Structure::of_blocks(&wall, held(), 8);
        assert_eq!(settled(&mut structure, &wall), Settling::Settled);
        assert!(structure.bonds.iter().any(|bond| bond.boost > 1.0));
        fill(&mut wall, [8, 21, 0], [15, 21, 7], MaterialType::Empty);
        fill(&mut wall, [8, 20, 2], [15, 20, 7], MaterialType::Empty);
        let Settling::Broken(severance) = settled(&mut structure, &wall) else {
            panic!("a block that hangs by two voxels comes away");
        };
        let mut cells = Vec::new();
        severance.cells(&wall, &mut cells);
        assert!(!cells.is_empty());
        assert!(cells.iter().all(|cell| cell.x >= 8), "{cells:?}");
    }

    /// A structure is measured on the grid it was made of even when the
    /// grid it is handed first has already lost a part, and what was lost
    /// then counts against it.
    #[test]
    fn the_structure_is_measured_as_it_was_built() {
        let mut table = grid([48, 32, 8]);
        fill(&mut table, [0, 24, 0], [47, 31, 7], MaterialType::Concrete);
        fill(&mut table, [0, 0, 0], [7, 23, 7], MaterialType::Plaster);
        fill(&mut table, [40, 0, 0], [47, 23, 7], MaterialType::Plaster);
        let built = table.clone();
        let mut structure = Structure::of_blocks(&built, held(), 8);
        fill(&mut table, [40, 8, 0], [47, 15, 7], MaterialType::Empty);
        fill(&mut table, [1, 8, 0], [7, 15, 7], MaterialType::Empty);
        fill(&mut table, [0, 8, 1], [0, 15, 7], MaterialType::Empty);
        let Settling::Broken(severance) = settled(&mut structure, &table) else {
            panic!("a top on a leg one voxel thick comes away");
        };
        assert!(structure.calibrated());
        let mut cells = Vec::new();
        severance.cells(&table, &mut cells);
        assert!(!cells.is_empty());
    }

    /// A loose beam that lands on its two ends holds under its weight and
    /// breaks between them under forty times that, as when it is stopped
    /// hard, along breaks one voxel thin.
    #[test]
    fn a_beam_that_lands_on_its_ends_breaks_when_it_is_stopped_hard() {
        let mut beam = grid([64, 8, 8]);
        fill(&mut beam, [0, 0, 0], [63, 7, 7], MaterialType::Concrete);
        let ends = vec![Vec3::new(0.4, 0.0, 0.4), Vec3::new(6.0, 0.0, 0.4)];
        let mut gentle = Structure::resting(&beam, Vec3::new(0.0, -9.81, 0.0), ends.clone());
        assert_eq!(settled(&mut gentle, &beam), Settling::Settled);
        assert_eq!(gentle.size().block, LANDING_BLOCK);
        let mut hard = Structure::resting(&beam, Vec3::new(0.0, -9.81 * 40.0, 0.0), ends);
        let Settling::Broken(severance) = settled(&mut hard, &beam) else {
            panic!("the beam breaks");
        };
        let mut cells = Vec::new();
        severance.cells(&beam, &mut cells);
        assert!(!cells.is_empty());
        assert!(
            cells
                .iter()
                .all(|cell| cell.x % 16 == 0 || cell.x % 16 == 15)
        );
        let mut afloat = Structure::resting(&beam, Vec3::new(0.0, -9.81 * 40.0, 0.0), Vec::new());
        assert_eq!(settled(&mut afloat, &beam), Settling::Settled);
    }

    /// What is set on a structure weighs on it: a column bears a load its
    /// foot can carry and gives way under one it cannot.
    #[test]
    fn a_column_gives_way_under_a_load_it_cannot_carry() {
        let mut column = grid([8, 80, 8]);
        fill(&mut column, [0, 0, 0], [7, 79, 7], MaterialType::Concrete);
        let mut structure = Structure::of_blocks(&column, held(), 8);
        assert_eq!(settled(&mut structure, &column), Settling::Settled);
        let load = |newtons: f32| {
            vec![Load {
                at: Vec3::new(0.4, 7.9, 0.4),
                force: Vec3::new(0.0, -newtons, 0.0),
            }]
        };
        structure.set_loads(load(640_000.0));
        assert_eq!(settled(&mut structure, &column), Settling::Settled);
        structure.set_loads(load(64.0e6));
        assert!(matches!(
            settled(&mut structure, &column),
            Settling::Broken(_)
        ));
    }

    /// A part that comes loose is severed from what it stood on, and a long
    /// one is also broken into chunks, where a short one stays whole. It is
    /// severed once.
    #[test]
    fn a_part_that_comes_loose_is_broken_into_chunks() {
        for (cells, chunked) in [(160, true), (40, false)] {
            let mut wall = grid([cells, 16, 16]);
            fill(
                &mut wall,
                [0, 0, 0],
                [cells - 1, 15, 15],
                MaterialType::Brick,
            );
            let mut structure = Structure::of_blocks(&wall, held(), 8);
            structure.follow(&wall);
            let loose: Vec<bool> = (0..structure.nodes.len())
                .map(|node| structure.block_of(node)[1] > 0)
                .collect();
            let Some(severance) = structure.sever(&loose) else {
                panic!("the top of the wall comes away");
            };
            let chunks: std::collections::BTreeSet<u32> = severance
                .labels
                .iter()
                .copied()
                .filter(|&label| label != 0 && label != KEPT && label != AIR)
                .collect();
            assert_eq!(chunks.len() > 1, chunked, "{cells} cells");
            let mut parted = Vec::new();
            severance.cells(&wall, &mut parted);
            assert!(!parted.is_empty());
            assert!(parted.iter().all(|cell| cell.y >= 8));
            assert!(structure.sever(&loose).is_none(), "a part is severed once");
        }
    }

    /// A part that juts out a little is held by what it hangs on, and one
    /// that juts out far is not: only the far part comes away.
    #[test]
    fn what_juts_out_too_far_comes_away() {
        let mut wall = grid([160, 48, 8]);
        fill(&mut wall, [0, 0, 0], [159, 47, 7], MaterialType::Plaster);
        let mut structure = Structure::of_blocks(&wall, held(), 8);
        assert_eq!(settled(&mut structure, &wall), Settling::Settled);
        fill(&mut wall, [72, 0, 0], [87, 7, 7], MaterialType::Empty);
        assert_eq!(settled(&mut structure, &wall), Settling::Settled);
        fill(&mut wall, [16, 0, 0], [159, 7, 7], MaterialType::Empty);
        let Settling::Broken(severance) = settled(&mut structure, &wall) else {
            panic!("a wall that juts out fourteen metres comes away");
        };
        let mut cells = Vec::new();
        severance.cells(&wall, &mut cells);
        assert!(cells.iter().all(|cell| cell.x >= 8), "{cells:?}");
    }

    /// A shelf whose weight its root could carry in shear snaps off all the
    /// same when it juts out too far for its depth: three blocks hold, five
    /// tip, and five that are three blocks deep hold.
    #[test]
    fn a_long_thin_shelf_tips_where_a_deep_one_holds() {
        let column = {
            let mut built = grid([56, 48, 8]);
            fill(&mut built, [0, 0, 0], [7, 47, 7], MaterialType::Concrete);
            built
        };
        let with_shelf = |blocks: u32, deep: u32| {
            let mut shelved = column.clone();
            fill(
                &mut shelved,
                [8, 48 - 8 * deep, 0],
                [8 + 8 * blocks - 1, 47, 7],
                MaterialType::Concrete,
            );
            let mut structure = Structure::of_blocks(&column, held(), 8);
            settled(&mut structure, &shelved)
        };
        assert_eq!(with_shelf(3, 1), Settling::Settled);
        assert!(matches!(with_shelf(5, 1), Settling::Broken(_)));
        assert_eq!(with_shelf(5, 3), Settling::Settled);
    }
}
