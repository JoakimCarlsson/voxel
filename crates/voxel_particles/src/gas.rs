//! The gas solver: pressure and viscosity between smoke particles and the
//! stirring of movers, run on a sorted spatial hash.

use std::num::NonZero;
use std::sync::Mutex;

use voxel_document::Gas;
use voxel_math::{Basis, Transform, Vec3, clamp, max};
use voxel_tasks::Pool;

use crate::emitter::EmitterHandle;
use crate::particle::ParticleMover;
use crate::random::{mix_bits, unit_random};
use crate::sim::safe_normalize;

/// The offset that makes grid cell coordinates non negative in a key.
const KEY_OFFSET: i64 = 1 << 20;
/// The mask of one packed coordinate.
const KEY_MASK: u64 = (1 << 21) - 1;
/// How far beyond its extents a mover stirs gas, as a multiple.
const MOVER_REACH: f32 = 1.5;
/// How fast a mover drags gas along.
const MOVER_WAKE_RATE: f32 = 6.0;

/// A gas body index keyed by its spatial hash cell.
#[derive(Clone, Copy)]
struct GasEntry {
    /// The packed cell.
    key: u64,
    /// The index of the body.
    index: usize,
}

/// A particle's world space state while the gas solver runs.
pub(crate) struct GasBody {
    /// The emitter that owns the particle.
    pub emitter: EmitterHandle,
    /// The index of the particle in the emitter.
    pub particle: usize,
    /// The seed of the particle.
    pub seed: u32,
    /// The gas settings of the particle's effect.
    pub gas: Gas,
    /// The emitter pose when the particle is local to it.
    pub to_world: Option<Transform>,
    /// World position.
    pub position: Vec3,
    /// World velocity.
    pub velocity: Vec3,
    /// World size.
    pub size: f32,
    /// Seconds of one substep.
    pub step: f32,
}

/// Reusable buffers for the gas solver, and the threads it spreads over.
#[derive(Default)]
pub(crate) struct GasScratch {
    /// The bodies of the current substep.
    pub bodies: Vec<GasBody>,
    /// The spatial hash.
    entries: Vec<GasEntry>,
    /// The bodies in the order of the spatial hash.
    sorted: SortedBodies,
    /// The cells of the spatial hash that hold a body, by key.
    runs: Vec<CellRun>,
    /// For each run, the runs of the cells around its cell.
    around: Vec<[(usize, usize); 27]>,
    /// The run each sorted body is in.
    run_of: Vec<usize>,
    /// What the pressure pass adds up for each sorted body.
    sums: Vec<PressureSum>,
    /// The accumulated push of each body.
    push: Vec<Vec3>,
    /// The accumulated velocity blend of each body.
    blend: Vec<Vec3>,
    /// The accumulated weight of each body.
    weight: Vec<f32>,
    /// The threads the passes are spread over, started the first time there
    /// are enough bodies to spread.
    pool: Option<Pool>,
}

/// Packs three integer cell coordinates into one 63 bit spatial hash key.
fn gas_key(x: i64, y: i64, z: i64) -> u64 {
    let pack = |value: i64| (value + KEY_OFFSET) as u64 & KEY_MASK;
    pack(x) | (pack(y) << 21) | (pack(z) << 42)
}

/// Returns the integer grid cell containing `position` for cell size `reach`.
fn gas_cell(position: Vec3, reach: f32) -> [i64; 3] {
    [
        (position.x / reach).floor() as i64,
        (position.y / reach).floor() as i64,
        (position.z / reach).floor() as i64,
    ]
}

/// Returns the unit direction pushing `body` away from `other`, a seeded random
/// one when they coincide.
fn separation(body: &GasBody, other: &GasBody, offset: Vec3) -> Vec3 {
    let size = offset.length();
    if size > 1e-6 {
        return offset / size;
    }
    let mixed = mix_bits(body.seed ^ mix_bits(other.seed));
    safe_normalize(
        Vec3::new(
            unit_random(mixed, 1) - 0.5,
            unit_random(mixed, 2) - 0.5,
            unit_random(mixed, 3) - 0.5,
        ),
        Vec3::new(0.0, 1.0, 0.0),
    )
}

/// Bodies a block of the pressure pass works out at once.
const LANES: usize = 8;

/// The gas bodies as the pressure pass reads them: what a pair of bodies is
/// tested with and nothing else, one list per number, in the order of the
/// spatial hash, so that the bodies of a cell lie side by side and a block of
/// them is worked out together. Every list ends in [`LANES`] spare entries,
/// so that a block may start at the last body.
#[derive(Default)]
struct SortedBodies {
    /// World positions along X.
    x: Vec<f32>,
    /// World positions along Y.
    y: Vec<f32>,
    /// World positions along Z.
    z: Vec<f32>,
    /// World velocities along X.
    velocity_x: Vec<f32>,
    /// World velocities along Y.
    velocity_y: Vec<f32>,
    /// World velocities along Z.
    velocity_z: Vec<f32>,
    /// World sizes.
    size: Vec<f32>,
    /// The index of each body.
    index: Vec<usize>,
}

/// What a body gets from each body of a block: the direction away from it,
/// the velocity blend, how far the two overlap, their distance, and whether
/// they overlap at all.
struct PairBlock {
    /// The unit direction away from the other body, along X.
    away_x: [f32; LANES],
    /// The unit direction away from the other body, along Y.
    away_y: [f32; LANES],
    /// The unit direction away from the other body, along Z.
    away_z: [f32; LANES],
    /// The velocity difference times the overlap, along X.
    blend_x: [f32; LANES],
    /// The velocity difference times the overlap, along Y.
    blend_y: [f32; LANES],
    /// The velocity difference times the overlap, along Z.
    blend_z: [f32; LANES],
    /// One at no distance, falling to zero at the range of the pair.
    overlap: [f32; LANES],
    /// The distance between the two.
    distance: [f32; LANES],
    /// Whether the two are within range of each other.
    near: [bool; LANES],
}

/// The [`LANES`] numbers of `list` from `at`.
fn lanes(list: &[f32], at: usize) -> [f32; LANES] {
    let mut taken = [0.0; LANES];
    taken.copy_from_slice(&list[at..at + LANES]);
    taken
}

impl SortedBodies {
    /// Forgets every body.
    fn clear(&mut self) {
        self.x.clear();
        self.y.clear();
        self.z.clear();
        self.velocity_x.clear();
        self.velocity_y.clear();
        self.velocity_z.clear();
        self.size.clear();
        self.index.clear();
    }

    /// Adds a body, the one at `index` of the bodies.
    fn push(&mut self, body: &GasBody, index: usize) {
        self.x.push(body.position.x);
        self.y.push(body.position.y);
        self.z.push(body.position.z);
        self.velocity_x.push(body.velocity.x);
        self.velocity_y.push(body.velocity.y);
        self.velocity_z.push(body.velocity.z);
        self.size.push(body.size);
        self.index.push(index);
    }

    /// Adds the spare entries after the last body.
    fn pad(&mut self) {
        for list in [
            &mut self.x,
            &mut self.y,
            &mut self.z,
            &mut self.velocity_x,
            &mut self.velocity_y,
            &mut self.velocity_z,
            &mut self.size,
        ] {
            list.resize(list.len() + LANES, 0.0);
        }
    }

    /// What `body`, whose gas keeps bodies `spacing` sizes apart, gets from
    /// each of the [`LANES`] bodies from `at`. Every lane is worked out
    /// whether the two are near or not, with the arithmetic a pair takes
    /// alone, so the lanes go through the processor side by side.
    fn block(&self, at: usize, body: &GasBody, spacing: f32) -> PairBlock {
        let (x, y, z) = (lanes(&self.x, at), lanes(&self.y, at), lanes(&self.z, at));
        let velocity_x = lanes(&self.velocity_x, at);
        let velocity_y = lanes(&self.velocity_y, at);
        let velocity_z = lanes(&self.velocity_z, at);
        let size = lanes(&self.size, at);
        let mut block = PairBlock {
            away_x: [0.0; LANES],
            away_y: [0.0; LANES],
            away_z: [0.0; LANES],
            blend_x: [0.0; LANES],
            blend_y: [0.0; LANES],
            blend_z: [0.0; LANES],
            overlap: [0.0; LANES],
            distance: [0.0; LANES],
            near: [false; LANES],
        };
        for lane in 0..LANES {
            let offset_x = body.position.x - x[lane];
            let offset_y = body.position.y - y[lane];
            let offset_z = body.position.z - z[lane];
            let range = 0.5 * (body.size + size[lane]) * spacing;
            let distance = (offset_x * offset_x + offset_y * offset_y + offset_z * offset_z).sqrt();
            let overlap = 1.0 - (distance / range);
            block.away_x[lane] = offset_x / distance;
            block.away_y[lane] = offset_y / distance;
            block.away_z[lane] = offset_z / distance;
            block.blend_x[lane] = (velocity_x[lane] - body.velocity.x) * overlap;
            block.blend_y[lane] = (velocity_y[lane] - body.velocity.y) * overlap;
            block.blend_z[lane] = (velocity_z[lane] - body.velocity.z) * overlap;
            block.overlap[lane] = overlap;
            block.distance[lane] = distance;
            let apart = (range <= 0.0) | (distance >= range);
            block.near[lane] = !apart;
        }
        block
    }
}

/// The entries of the sorted spatial hash that share one cell.
#[derive(Clone, Copy)]
struct CellRun {
    /// The packed cell.
    key: u64,
    /// The first entry of the cell.
    start: usize,
    /// One past the last entry of the cell.
    end: usize,
}

/// What the pressure pass adds up for one body.
#[derive(Clone, Copy, Default)]
struct PressureSum {
    /// The push away from its neighbours.
    push: Vec3,
    /// The blend toward the velocities of its neighbours.
    blend: Vec3,
    /// How much its neighbours overlap it.
    weight: f32,
}

/// Bodies from which the solver spreads its passes over threads: under it a
/// pass is over before the threads have woken.
const SPREAD_FROM: usize = 384;

/// Most threads a pass is spread over, the calling one among them.
const SPREAD_THREADS: usize = 8;

/// Bodies a thread takes at a time.
const SPREAD_GRAIN: usize = 32;

/// The threads the passes are spread over, the calling one among them: as
/// many as the machine has to spare, up to [`SPREAD_THREADS`].
fn spare_threads() -> u32 {
    std::thread::available_parallelism()
        .map_or(1, NonZero::get)
        .saturating_sub(1)
        .clamp(1, SPREAD_THREADS) as u32
}

/// Calls `work` with every block of [`SPREAD_GRAIN`] of `items` and the place
/// of the block's first item, on the threads of `pool`, or on the calling one
/// alone without a pool. A thread takes the next block when it is done with
/// one, so blocks that take long do not hold the others up. What `work` does
/// to an item may depend on nothing another call writes, so the outcome is
/// the same on any number of threads.
fn spread<T: Send>(items: &mut [T], pool: Option<&Pool>, work: impl Fn(usize, &mut [T]) + Sync) {
    let Some(pool) = pool.filter(|_| items.len() > SPREAD_GRAIN) else {
        work(0, items);
        return;
    };
    let blocks = Mutex::new(items.chunks_mut(SPREAD_GRAIN).enumerate());
    pool.run(|_| {
        loop {
            let next = blocks.lock().ok().and_then(|mut blocks| blocks.next());
            let Some((block, items)) = next else {
                return;
            };
            work(block * SPREAD_GRAIN, items);
        }
    });
}

impl GasScratch {
    /// Sorts the bodies into the spatial hash: the cell of each, the bodies
    /// in the order of their cells, the run of each cell and the runs of the
    /// cells around it. Returns false when no body reaches any other.
    fn sort_bodies(&mut self) -> bool {
        let mut reach = 0.0_f32;
        for body in &self.bodies {
            reach = max(reach, body.size * body.gas.spacing);
        }
        if reach <= 0.0 {
            return false;
        }
        self.entries.clear();
        for (index, body) in self.bodies.iter().enumerate() {
            let cell = gas_cell(body.position, reach);
            self.entries.push(GasEntry {
                key: gas_key(cell[0], cell[1], cell[2]),
                index,
            });
        }
        self.entries.sort_by_key(|entry| entry.key);
        self.sorted.clear();
        self.runs.clear();
        for (place, entry) in self.entries.iter().enumerate() {
            self.sorted.push(&self.bodies[entry.index], entry.index);
            match self.runs.last_mut() {
                Some(run) if run.key == entry.key => run.end = place + 1,
                _ => self.runs.push(CellRun {
                    key: entry.key,
                    start: place,
                    end: place + 1,
                }),
            }
        }
        self.sorted.pad();
        self.around.clear();
        self.run_of.clear();
        for (number, run) in self.runs.iter().enumerate() {
            let cell = gas_cell(self.bodies[self.sorted.index[run.start]].position, reach);
            let mut around = [(0_usize, 0_usize); 27];
            let mut slot = 0;
            for dz in -1..=1_i64 {
                for dy in -1..=1_i64 {
                    for dx in -1..=1_i64 {
                        let key = gas_key(cell[0] + dx, cell[1] + dy, cell[2] + dz);
                        if let Ok(found) = self.runs.binary_search_by_key(&key, |other| other.key) {
                            around[slot] = (self.runs[found].start, self.runs[found].end);
                        }
                        slot += 1;
                    }
                }
            }
            self.around.push(around);
            self.run_of.resize(run.end, number);
        }
        true
    }

    /// What the body at `place` of the sorted bodies gets from the bodies of
    /// the cells around its own: cell by cell and, within a cell, in the
    /// order the bodies were gathered, a block of them at a time.
    fn pressure_at(&self, place: usize) -> PressureSum {
        let index = self.sorted.index[place];
        let body = &self.bodies[index];
        let spacing = body.gas.spacing;
        let mut sum = PressureSum::default();
        for &(start, end) in &self.around[self.run_of[place]] {
            let mut at = start;
            while at < end {
                let block = self.sorted.block(at, body, spacing);
                for lane in 0..(end - at).min(LANES) {
                    let other = self.sorted.index[at + lane];
                    if !block.near[lane] || other == index {
                        continue;
                    }
                    let away = if block.distance[lane] > 1e-6 {
                        Vec3::new(block.away_x[lane], block.away_y[lane], block.away_z[lane])
                    } else {
                        let twin = &self.bodies[other];
                        separation(body, twin, body.position - twin.position)
                    };
                    sum.push += away * block.overlap[lane];
                    sum.blend += Vec3::new(
                        block.blend_x[lane],
                        block.blend_y[lane],
                        block.blend_z[lane],
                    );
                    sum.weight += block.overlap[lane];
                }
                at += LANES;
            }
        }
        sum
    }

    /// Accumulates pairwise push, velocity blend and weight for overlapping gas
    /// bodies using a sorted spatial hash, on the threads of `pool`.
    fn accumulate_pressure(&mut self, pool: Option<&Pool>) {
        if !self.sort_bodies() {
            return;
        }
        let mut sums = std::mem::take(&mut self.sums);
        sums.clear();
        sums.resize(self.bodies.len(), PressureSum::default());
        let scratch = &*self;
        spread(&mut sums, pool, |first, block| {
            for (offset, sum) in block.iter_mut().enumerate() {
                *sum = scratch.pressure_at(first + offset);
            }
        });
        for (place, sum) in sums.iter().enumerate() {
            let index = self.sorted.index[place];
            self.push[index] = sum.push;
            self.blend[index] = sum.blend;
            self.weight[index] = sum.weight;
        }
        self.sums = sums;
    }

    /// Applies pressure, viscosity and mover stirring to every body.
    ///
    /// A body is stirred by the movers that can reach it, in the order they
    /// were given, which is what stirring it with every mover in turn does:
    /// the movers are sorted into blocks of space first, so thousands of
    /// pieces of debris cost a body the few that are near it.
    pub(crate) fn resolve(&mut self, movers: &[ParticleMover]) {
        if self.bodies.len() < SPREAD_FROM {
            self.resolve_on(movers, None);
            return;
        }
        let pool = self
            .pool
            .take()
            .unwrap_or_else(|| Pool::new(spare_threads()));
        self.resolve_on(movers, Some(&pool));
        self.pool = Some(pool);
    }

    /// Applies pressure, viscosity and mover stirring to every body on the
    /// threads of `pool`. A body is worked out from the bodies and the
    /// movers as they stood before the pass and from nothing a thread wrote,
    /// so the number of threads does not show in the outcome.
    fn resolve_on(&mut self, movers: &[ParticleMover], pool: Option<&Pool>) {
        let count = self.bodies.len();
        self.push.clear();
        self.push.resize(count, Vec3::ZERO);
        self.blend.clear();
        self.blend.resize(count, Vec3::ZERO);
        self.weight.clear();
        self.weight.resize(count, 0.0);
        self.accumulate_pressure(pool);
        let largest = self
            .bodies
            .iter()
            .fold(0.0_f32, |largest, body| max(largest, body.size * 0.5));
        let around = self.bodies.iter().fold(None, |around, body| match around {
            None => Some((body.position, body.position)),
            Some((low, high)) => Some((lowest(low, body.position), highest(high, body.position))),
        });
        let near = MoverBlocks::new(movers, largest, around);
        let mut bodies = std::mem::take(&mut self.bodies);
        let scratch = &*self;
        spread(&mut bodies, pool, |first, block| {
            for (offset, body) in block.iter_mut().enumerate() {
                let index = first + offset;
                let weight = scratch.weight[index];
                body.velocity += scratch.push[index] * (body.gas.pressure * body.step);
                if weight > 0.0 {
                    let blend = clamp(body.gas.viscosity * body.step * 10.0, 0.0, 1.0);
                    body.velocity += scratch.blend[index] * (blend / weight);
                }
                near.stir(body, movers);
            }
        });
        self.bodies = bodies;
    }
}

/// The lower of two points on every axis.
fn lowest(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z))
}

/// The higher of two points on every axis.
fn highest(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(max(a.x, b.x), max(a.y, b.y), max(a.z, b.z))
}

/// Metres along a side of the blocks of space movers are sorted into.
const MOVER_BLOCK: f32 = 4.0;

/// Most blocks a mover is listed in; one that reaches further is kept in a
/// list of its own that every body looks at.
const MOVER_BLOCK_LIMIT: i64 = 64;

/// Blocks kept around the bodies on every side, for the movers that reach a
/// body another mover pushed out of where the bodies were.
const MOVER_MARGIN_BLOCKS: i64 = 2;

/// Most blocks movers are sorted into; bodies spread over more space than
/// that many blocks of [`MOVER_BLOCK`] hold are given larger blocks.
const MOVER_BLOCKS: i64 = 1 << 18;

/// Which movers can reach into each block of the space the bodies are in.
///
/// The blocks cover the bodies and [`MOVER_MARGIN_BLOCKS`] around them, and
/// a mover that reaches none of them is left out: a thousand fragments that
/// fly far from any smoke cost the pass a test each. The movers of all the
/// blocks lie in one list, a run for each block.
struct MoverBlocks {
    /// Metres along a side of a block.
    block: f32,
    /// The lowest block on each axis.
    low: [i64; 3],
    /// Blocks along each axis; none when there is no body.
    dims: [i64; 3],
    /// Where the movers of each block start in `listed`, and one past the
    /// last.
    starts: Vec<u32>,
    /// The movers that can reach into each block, a run for each block, in
    /// the order the movers were given.
    listed: Vec<u32>,
    /// The movers that reach into too many blocks to be listed in each, in
    /// the order the movers were given.
    wide: Vec<u32>,
    /// The frame of each mover.
    frames: Vec<MoverFrame>,
}

impl MoverBlocks {
    /// Sorts movers by where they can reach a body of at most `radius`
    /// among bodies that lie between the corners `around`. A mover reaches
    /// no further from its middle than the corner of its box, its stirring
    /// reach and the radius of the body together.
    fn new(movers: &[ParticleMover], radius: f32, around: Option<(Vec3, Vec3)>) -> Self {
        let mut sorted = Self {
            block: MOVER_BLOCK,
            low: [0; 3],
            dims: [0; 3],
            starts: vec![0],
            listed: Vec::new(),
            wide: Vec::new(),
            frames: movers.iter().map(MoverFrame::of).collect(),
        };
        let Some((low, high)) = around else {
            return sorted;
        };
        loop {
            let first = gas_cell(low, sorted.block);
            let last = gas_cell(high, sorted.block);
            sorted.low = first.map(|cell| cell - MOVER_MARGIN_BLOCKS);
            sorted.dims =
                [0, 1, 2].map(|axis| last[axis] - first[axis] + 1 + 2 * MOVER_MARGIN_BLOCKS);
            let blocks = sorted
                .dims
                .iter()
                .try_fold(1_i64, |all, &side| all.checked_mul(side));
            if blocks.is_some_and(|blocks| blocks <= MOVER_BLOCKS) || !sorted.block.is_finite() {
                break;
            }
            sorted.block *= 2.0;
        }
        let count = sorted.dims.iter().product::<i64>().max(0) as usize;
        let mut spans: Vec<Option<([i64; 3], [i64; 3])>> = Vec::with_capacity(movers.len());
        let mut counts = vec![0_u32; count + 1];
        for (index, mover) in movers.iter().enumerate() {
            let extent = mover.half_extents;
            let scale = max(
                max(
                    mover.transform.basis.x.length(),
                    mover.transform.basis.y.length(),
                ),
                max(mover.transform.basis.z.length(), 1.0),
            );
            let reach = (extent.length() * scale
                + max(max(extent.x, extent.y), extent.z) * MOVER_REACH
                + radius)
                * 1.01
                + 0.01;
            let middle = mover.transform.origin;
            let from = gas_cell(middle - Vec3::new(reach, reach, reach), sorted.block);
            let to = gas_cell(middle + Vec3::new(reach, reach, reach), sorted.block);
            let covered = (to[0] - from[0] + 1) * (to[1] - from[1] + 1) * (to[2] - from[2] + 1);
            if !reach.is_finite() || covered > MOVER_BLOCK_LIMIT || covered <= 0 {
                sorted.wide.push(index as u32);
                spans.push(None);
                continue;
            }
            let first = [0, 1, 2].map(|axis| (from[axis] - sorted.low[axis]).max(0));
            let last =
                [0, 1, 2].map(|axis| (to[axis] - sorted.low[axis]).min(sorted.dims[axis] - 1));
            if (0..3).any(|axis| first[axis] > last[axis]) {
                spans.push(None);
                continue;
            }
            sorted.each_block(first, last, |block| counts[block] += 1);
            spans.push(Some((first, last)));
        }
        let mut next = 0;
        for slot in &mut counts {
            let held = *slot;
            *slot = next;
            next += held;
        }
        let mut listed = vec![0_u32; next as usize];
        let mut cursor = counts.clone();
        for (index, span) in spans.iter().enumerate() {
            let Some((first, last)) = *span else {
                continue;
            };
            sorted.each_block(first, last, |block| {
                listed[cursor[block] as usize] = index as u32;
                cursor[block] += 1;
            });
        }
        sorted.listed = listed;
        sorted.starts = counts;
        sorted
    }

    /// Calls `visit` with the place of every block from `first` through
    /// `last`, both inside the blocks.
    fn each_block(&self, first: [i64; 3], last: [i64; 3], mut visit: impl FnMut(usize)) {
        for z in first[2]..=last[2] {
            for y in first[1]..=last[1] {
                let row = (z * self.dims[1] + y) * self.dims[0];
                for x in first[0]..=last[0] {
                    visit((row + x) as usize);
                }
            }
        }
    }

    /// The movers that can reach a point, in the order they were given; none
    /// for a point outside the blocks.
    fn at(&self, position: Vec3) -> &[u32] {
        let cell = gas_cell(position, self.block);
        let within = [0, 1, 2].map(|axis| cell[axis] - self.low[axis]);
        if (0..3).any(|axis| within[axis] < 0 || within[axis] >= self.dims[axis]) {
            return &[];
        }
        let block = ((within[2] * self.dims[1] + within[1]) * self.dims[0] + within[0]) as usize;
        &self.listed[self.starts[block] as usize..self.starts[block + 1] as usize]
    }

    /// Stirs a body with every mover that can reach it, in the order the
    /// movers were given. A mover that moves the body may bring it within
    /// reach of others, so the movers near the body are looked up again from
    /// where it now is, and the stirring goes on with the movers after that
    /// one.
    fn stir(&self, body: &mut GasBody, movers: &[ParticleMover]) {
        let mut near = self.at(body.position);
        let (mut next_near, mut next_wide) = (0, 0);
        loop {
            let index = match (near.get(next_near), self.wide.get(next_wide)) {
                (Some(&listed), Some(&wide)) if wide < listed => {
                    next_wide += 1;
                    wide
                }
                (Some(&listed), _) => {
                    next_near += 1;
                    listed
                }
                (None, Some(&wide)) => {
                    next_wide += 1;
                    wide
                }
                (None, None) => return,
            };
            let before = gas_cell(body.position, self.block);
            stir(body, &movers[index as usize], &self.frames[index as usize]);
            if gas_cell(body.position, self.block) != before {
                near = self.at(body.position);
                next_near = near.partition_point(|&listed| listed <= index);
            }
        }
    }
}

/// The axes of a mover's box at unit length, and the furthest from its middle
/// that a point of the box lies. Worked out once for a mover and used for
/// every body it is tried against.
#[derive(Clone, Copy)]
struct MoverFrame {
    /// The axes of the box.
    rotation: Basis,
    /// Turns a direction of the world into the frame of the box.
    to_local: Basis,
    /// The distance from the middle of the box to its corner.
    corner: f32,
}

impl MoverFrame {
    /// The frame of a mover.
    fn of(mover: &ParticleMover) -> Self {
        let rotation = Basis::new(
            safe_normalize(mover.transform.basis.x, Vec3::new(1.0, 0.0, 0.0)),
            safe_normalize(mover.transform.basis.y, Vec3::new(0.0, 1.0, 0.0)),
            safe_normalize(mover.transform.basis.z, Vec3::new(0.0, 0.0, 1.0)),
        );
        Self {
            rotation,
            to_local: rotation.transposed(),
            corner: mover.half_extents.length(),
        }
    }
}

/// Pushes a gas body with a moving box, adding surface velocity and moving it
/// out when it penetrates. A gas whose `stir` is zero is left alone: movers
/// pass through it. A body further from the middle of the box than its
/// corner and the reach together is out of reach, which is told before
/// anything is turned into the frame of the box.
fn stir(body: &mut GasBody, mover: &ParticleMover, frame: &MoverFrame) {
    let strength = body.gas.stir;
    if strength <= 0.0 {
        return;
    }
    let extent = mover.half_extents;
    let offset = body.position - mover.transform.origin;
    let bound =
        (frame.corner + max(max(extent.x, extent.y), extent.z) * MOVER_REACH + body.size * 0.5)
            * 1.01;
    if offset.dot(offset) > bound * bound {
        return;
    }
    let rotation = frame.rotation;
    let local = frame.to_local * offset;

    let closest = Vec3::new(
        clamp(local.x, -extent.x, extent.x),
        clamp(local.y, -extent.y, extent.y),
        clamp(local.z, -extent.z, extent.z),
    );
    let radius = body.size * 0.5;
    let reach = max(max(extent.x, extent.y), extent.z) * MOVER_REACH + radius;
    let outside = local - closest;
    let distance = outside.length();
    if distance > reach {
        return;
    }
    let arm = rotation * closest;
    let surface_velocity = mover.velocity + mover.angular_velocity.cross(arm);
    let weight = 1.0 - (distance / reach);
    let wake = clamp(strength * weight * body.step * MOVER_WAKE_RATE, 0.0, 1.0);
    body.velocity = body.velocity.lerp(surface_velocity, wake);
    if distance >= radius {
        return;
    }
    let normal = if distance > 1e-6 {
        outside / distance
    } else {
        let depth = extent - local.abs();
        if depth.x <= depth.y && depth.x <= depth.z {
            Vec3::new(if local.x < 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0)
        } else if depth.y <= depth.z {
            Vec3::new(0.0, if local.y < 0.0 { -1.0 } else { 1.0 }, 0.0)
        } else {
            Vec3::new(0.0, 0.0, if local.z < 0.0 { -1.0 } else { 1.0 })
        }
    };
    let face = if distance > 1e-6 {
        closest
    } else {
        Vec3::new(
            if normal.x != 0.0 {
                normal.x * extent.x
            } else {
                local.x
            },
            if normal.y != 0.0 {
                normal.y * extent.y
            } else {
                local.y
            },
            if normal.z != 0.0 {
                normal.z * extent.z
            } else {
                local.z
            },
        )
    };
    let world_normal = rotation * normal;
    body.position = mover.transform.origin + (rotation * face) + (world_normal * radius);
    let into = (body.velocity - surface_velocity).dot(world_normal);
    if into < 0.0 {
        body.velocity -= world_normal * (into * strength);
    }
}

#[cfg(test)]
mod tests {
    //! Stirring with the movers near a body against stirring with them all,
    //! and the pressure pass against a search of the hash for every body.

    use super::*;
    use voxel_math::Quat;

    /// A number below `limit` from a seed, which it advances.
    fn next(seed: &mut u64, limit: u32) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed % u64::from(limit)) as f32
    }

    /// A gas body at a point.
    fn body(position: Vec3, size: f32) -> GasBody {
        GasBody {
            emitter: EmitterHandle::default(),
            particle: 0,
            seed: 1,
            gas: Gas {
                enabled: true,
                ..Gas::default()
            },
            to_world: None,
            position,
            velocity: Vec3::new(0.3, -0.2, 0.1),
            size,
            step: 1.0 / 60.0,
        }
    }

    /// The push, blend and weight of every body, each body searching the
    /// sorted hash for the cells around it and adding up what it finds there.
    fn pressure_by_search(bodies: &[GasBody]) -> (Vec<Vec3>, Vec<Vec3>, Vec<f32>) {
        let reach = bodies.iter().fold(0.0_f32, |reach, body| {
            max(reach, body.size * body.gas.spacing)
        });
        let mut entries: Vec<GasEntry> = bodies
            .iter()
            .enumerate()
            .map(|(index, body)| {
                let cell = gas_cell(body.position, reach);
                GasEntry {
                    key: gas_key(cell[0], cell[1], cell[2]),
                    index,
                }
            })
            .collect();
        entries.sort_by_key(|entry| entry.key);
        let mut push = vec![Vec3::ZERO; bodies.len()];
        let mut blend = vec![Vec3::ZERO; bodies.len()];
        let mut weight = vec![0.0_f32; bodies.len()];
        for entry in &entries {
            let body = &bodies[entry.index];
            let cell = gas_cell(body.position, reach);
            for dz in -1..=1_i64 {
                for dy in -1..=1_i64 {
                    for dx in -1..=1_i64 {
                        let key = gas_key(cell[0] + dx, cell[1] + dy, cell[2] + dz);
                        let first = entries.partition_point(|candidate| candidate.key < key);
                        for next in entries[first..].iter().take_while(|next| next.key == key) {
                            if next.index == entry.index {
                                continue;
                            }
                            let other = &bodies[next.index];
                            let offset = body.position - other.position;
                            let range = 0.5 * (body.size + other.size) * body.gas.spacing;
                            let distance = offset.length();
                            if range <= 0.0 || distance >= range {
                                continue;
                            }
                            let overlap = 1.0 - (distance / range);
                            push[entry.index] += separation(body, other, offset) * overlap;
                            blend[entry.index] += (other.velocity - body.velocity) * overlap;
                            weight[entry.index] += overlap;
                        }
                    }
                }
            }
        }
        (push, blend, weight)
    }

    /// A dense cloud of gas bodies of many sizes, some of them in the same
    /// place.
    fn cloud() -> Vec<GasBody> {
        let mut seed = 0x1234_5678_9ABC_DEF1_u64;
        let mut bodies = Vec::new();
        for index in 0..900_u32 {
            let position = Vec3::new(
                next(&mut seed, 600) * 0.01 - 3.0,
                next(&mut seed, 400) * 0.01,
                next(&mut seed, 600) * 0.01 - 3.0,
            );
            let mut made = body(position, 0.1 + next(&mut seed, 14) * 0.1);
            made.seed = index.wrapping_mul(0x9E37_79B9);
            made.velocity = Vec3::new(
                next(&mut seed, 40) * 0.1 - 2.0,
                next(&mut seed, 40) * 0.1,
                next(&mut seed, 40) * 0.1 - 2.0,
            );
            made.gas.spacing = 0.6 + next(&mut seed, 9) * 0.1;
            bodies.push(made);
            if index % 97 == 0 {
                let mut twin = body(position, 0.4);
                twin.seed = index + 7;
                bodies.push(twin);
            }
        }
        bodies
    }

    /// The pressure pass gives every body, bit for bit, what the body gets
    /// by searching the hash itself, on one thread and on several.
    #[test]
    fn the_pressure_pass_is_a_search_of_the_hash_for_every_body() {
        for threads in [1, 4] {
            let pool = Pool::new(threads);
            let mut scratch = GasScratch {
                bodies: cloud(),
                ..GasScratch::default()
            };
            let count = scratch.bodies.len();
            scratch.push.resize(count, Vec3::ZERO);
            scratch.blend.resize(count, Vec3::ZERO);
            scratch.weight.resize(count, 0.0);
            scratch.accumulate_pressure(Some(&pool));
            let (push, blend, weight) = pressure_by_search(&scratch.bodies);
            assert_eq!(scratch.push, push);
            assert_eq!(scratch.blend, blend);
            assert_eq!(scratch.weight, weight);
            let touched = weight.iter().filter(|&&weight| weight > 0.0).count();
            assert!(touched > count / 2, "only {touched} bodies overlap another");
        }
    }

    /// The solver leaves every body where it leaves it on one thread
    /// however many threads it is spread over, among movers that stir the
    /// bodies and push them out.
    #[test]
    fn the_solver_ends_the_same_on_any_number_of_threads() {
        let movers: Vec<ParticleMover> = (0..60)
            .map(|index| {
                let along = index as f32 * 0.1 - 3.0;
                ParticleMover {
                    transform: Transform::new(Basis::IDENTITY, Vec3::new(along, 2.0, -along)),
                    half_extents: Vec3::new(0.3, 0.2, 0.25),
                    velocity: Vec3::new(1.0, -4.0, 0.5),
                    angular_velocity: Vec3::new(0.0, 2.0, 0.4),
                }
            })
            .collect();
        let solved = |threads: Option<u32>| {
            let pool = threads.map(Pool::new);
            let mut scratch = GasScratch {
                bodies: cloud(),
                ..GasScratch::default()
            };
            scratch.resolve_on(&movers, pool.as_ref());
            scratch
                .bodies
                .iter()
                .map(|body| (body.position, body.velocity))
                .collect::<Vec<_>>()
        };
        let alone = solved(None);
        let before: Vec<Vec3> = cloud().iter().map(|body| body.position).collect();
        let pushed = alone
            .iter()
            .zip(&before)
            .filter(|((position, _), before)| position != *before)
            .count();
        assert!(pushed > 10, "only {pushed} bodies were pushed out");
        assert_eq!(solved(Some(2)), alone);
        assert_eq!(solved(Some(7)), alone);
    }

    /// Bodies stirred by the movers the blocks name end where bodies stirred
    /// by every mover in turn end, bit for bit: among hundreds of small
    /// movers, large ones that every body looks at, and movers that push a
    /// body out of the block it was in.
    #[test]
    fn stirring_with_the_movers_nearby_is_stirring_with_all() {
        let mut seed = 0x0BAD_5EED_1234_5678_u64;
        let movers: Vec<ParticleMover> = (0..400)
            .map(|index| {
                let large = index % 57 == 0;
                let side = if large {
                    9.0
                } else {
                    0.1 + next(&mut seed, 12) * 0.1
                };
                let turn = Quat::from_axis_angle(
                    Vec3::new(0.3, 1.0, 0.2).normalize(),
                    next(&mut seed, 628) * 0.01,
                );
                ParticleMover {
                    transform: Transform::new(
                        turn.to_basis(),
                        Vec3::new(
                            next(&mut seed, 300) * 0.1 - 15.0,
                            next(&mut seed, 120) * 0.1 - 6.0,
                            next(&mut seed, 300) * 0.1 - 15.0,
                        ),
                    ),
                    half_extents: Vec3::new(side, side * 0.6, side * 0.8),
                    velocity: Vec3::new(next(&mut seed, 40) * 0.1 - 2.0, 1.0, 0.5),
                    angular_velocity: Vec3::new(0.0, next(&mut seed, 30) * 0.1, 0.4),
                }
            })
            .collect();
        let around = (Vec3::new(-16.0, -7.0, -16.0), Vec3::new(16.0, 7.0, 16.0));
        let near = MoverBlocks::new(&movers, 1.3, Some(around));
        assert!(!near.wide.is_empty() && near.wide.len() < 20);
        let mut moved = 0;
        for _ in 0..3000 {
            let position = Vec3::new(
                next(&mut seed, 3200) * 0.01 - 16.0,
                next(&mut seed, 1400) * 0.01 - 7.0,
                next(&mut seed, 3200) * 0.01 - 16.0,
            );
            let size = 0.2 + next(&mut seed, 24) * 0.1;
            let mut every = body(position, size);
            for mover in &movers {
                let unbounded = MoverFrame {
                    corner: f32::INFINITY,
                    ..MoverFrame::of(mover)
                };
                stir(&mut every, mover, &unbounded);
            }
            let mut nearby = body(position, size);
            near.stir(&mut nearby, &movers);
            assert_eq!(nearby.position, every.position);
            assert_eq!(nearby.velocity, every.velocity);
            moved += usize::from(every.position != position);
        }
        assert!(moved > 200, "only {moved} bodies were pushed out");
    }

    /// A gas that is not stirred is neither dragged nor pushed out by a box
    /// that moves through it, where one that is stirred is both.
    #[test]
    fn a_gas_with_no_stir_is_left_alone() {
        let mover = ParticleMover {
            transform: Transform::IDENTITY,
            half_extents: Vec3::new(1.0, 1.0, 1.0),
            velocity: Vec3::new(0.0, -9.0, 0.0),
            angular_velocity: Vec3::ZERO,
        };
        let frame = MoverFrame::of(&mover);
        let inside = Vec3::new(0.2, 0.1, 0.0);
        let mut stirred = body(inside, 0.5);
        stir(&mut stirred, &mover, &frame);
        assert_ne!(stirred.position, inside);
        let mut still = body(inside, 0.5);
        still.gas.stir = 0.0;
        let before = still.velocity;
        stir(&mut still, &mover, &frame);
        assert_eq!(still.position, inside);
        assert_eq!(still.velocity, before);
    }
}
