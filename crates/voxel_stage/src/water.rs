//! Water: columns of water that flow over a bed, float what is lighter than
//! they are and are drawn as a surface.
//!
//! The water of a stage is a height field. A game owns where water is: it
//! gives the [`WaterWorld`] a simulated field around the action, with the
//! height of the ground under every column and the level water rests at
//! there, and a coarse backdrop for everything farther away. The field is
//! stepped with the physics: neighbouring columns exchange water through
//! virtual pipes driven by the difference of their surfaces, so water runs
//! downhill, fills what is dug and levels out. The columns on the rim of the
//! field are held at their resting level, which makes them the springs and the
//! sinks of whatever flows through.
//!
//! Dynamic voxel bodies are pushed up by the water they displace, voxel by
//! voxel, and dragged along by its flow, so a body lighter than water floats
//! downstream and a heavier one sinks.

use voxel_grid::VOXEL_SIZE_METERS;
use voxel_math::Vec3;
use voxel_render::frame::{WaterCell, WaterPatch, WaterSettings};

use crate::physics::rigid_of;
use crate::stage::Stage;
use voxel_scene::BodyKind;

/// The acceleration of gravity the water flows and floats by, in metres per
/// second squared.
const GRAVITY: f32 = 9.81;

/// The density of water in kilograms per cubic metre.
const WATER_DENSITY: f32 = 1000.0;

/// The deepest water a pipe carries at once, in metres; deeper water flows
/// as if it were this deep, which keeps the explicit step stable.
const PIPE_DEPTH: f32 = 4.0;

/// The share of its flow a pipe loses each second in deep water.
const FRICTION: f32 = 0.35;

/// How much more a pipe loses as the water gets shallow, in metres per
/// second: the loss per second is this over the depth.
const BED_FRICTION: f32 = 0.12;

/// The depth below which a column counts as dry, in metres.
const DRY_DEPTH: f32 = 0.004;

/// The fastest water is reported to move, in metres per second.
const MAX_SPEED: f32 = 8.0;

/// The depth the renderer reads as no water at all.
const ABSENT_DEPTH: f32 = -100.0;

/// A resting level that means a column holds no water of its own.
pub const NO_WATER: f32 = -1.0e9;

/// How fast water drags a body along, per second, for a body as dense as
/// water.
const DRAG: f32 = 1.6;

/// The most the water lifts a body, as a multiple of its weight.
const MAX_LIFT: f32 = 1.6;

/// The most depth one body adds to or takes from the water columns under
/// it in a step, in metres of one column.
const MAX_POUR: f32 = 0.4;

/// How far under the surface a voxel still moves the water above it.
const WAKE_DEPTH: f32 = 0.6;

/// How much more water a moving voxel shifts than its own volume, standing
/// in for the water it drags along.
const WAKE_GAIN: f32 = 4.0;

/// The shallowest water a body makes waves in, in metres. Taking water from
/// a column stops at its bed while adding has no such limit, so in a film of
/// water a body that jitters would pump the level up.
const WAKE_WATER: f32 = 0.3;

/// The slowest a voxel moves up or down, in metres per second, and still
/// makes waves, so a body at rest leaves the water alone.
const WAKE_SPEED: f32 = 0.25;

/// The share of a voxel that drags on the water as soon as it touches it.
const SURFACE_DRAG: f32 = 0.35;

/// The most of a body's slip the drag takes away in one step. Kept low
/// because drag at the corners of a body turns it several times harder
/// than it slows it, and a larger share would spin the body up.
const MAX_DRAG: f32 = 0.15;

/// The depth up to which a column is drawn at the level of deeper water
/// beside it, or not at all, instead of at its own, so a film of water on a
/// bank does not show as a sheet draped over it.
const SHALLOW_DEPTH: f32 = 0.12;

/// The most samples along the longest side of a body that buoyancy takes.
const BUOYANCY_SAMPLES: u32 = 10;

/// The share of its weight the water must carry before a body counts as
/// floating; a body carried less than this has sunk.
const SINKING_SHARE: f32 = 0.9;

/// The speed, in metres per second, below which a sunken body is left alone,
/// so that it can come to rest on the bed and fall asleep.
const RESTING_SPEED: f32 = 0.08;

/// The share of the way to its resting level a column is moved each second,
/// unless a field is told otherwise.
const LEVEL_PULL: f32 = 0.3;

/// The key of the simulated field among the water patches of a frame.
const FIELD_KEY: u32 = 0;

/// The key of the backdrop among the water patches of a frame.
const BACKDROP_KEY: u32 = 1;

/// The ground and the resting water level a game reports for one column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterColumn {
    /// World height of the ground.
    pub bed: f32,
    /// World height the water rests at; [`NO_WATER`] or anything below the
    /// bed for none.
    pub level: f32,
}

impl WaterColumn {
    /// A column of ground at `bed` with no water of its own.
    pub const fn dry(bed: f32) -> Self {
        Self {
            bed,
            level: NO_WATER,
        }
    }

    /// A column of ground at `bed` whose water rests at `level`.
    pub const fn filled(bed: f32, level: f32) -> Self {
        Self { bed, level }
    }
}

/// What the water is like at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterSample {
    /// World height of the surface.
    pub surface: f32,
    /// Metres of water under the surface.
    pub depth: f32,
    /// Velocity of the water along X, Y and Z; Y is always zero.
    pub velocity: Vec3,
}

/// A rectangle of simulated water columns.
#[derive(Clone, Debug)]
pub struct WaterField {
    /// World X and Z of the centre of the first column.
    origin: [f32; 2],
    /// Side of a column in metres.
    cell: f32,
    /// Columns along X and along Z.
    dims: [u32; 2],
    /// Ground height under each column.
    bed: Vec<f32>,
    /// Resting water level of each column.
    level: Vec<f32>,
    /// Metres of water in each column.
    depth: Vec<f32>,
    /// Flow out of each column towards -X, +X, -Z and +Z, in cubic metres
    /// per second.
    flux: Vec<[f32; 4]>,
    /// Velocity of the water in each column along X and Z.
    velocity: Vec<[f32; 2]>,
    /// The columns as the renderer draws them.
    cells: Vec<WaterCell>,
    /// Changes whenever the drawn columns do.
    version: u64,
    /// The share of the way to its resting level a column with one is moved
    /// each second.
    level_pull: f32,
}

/// The index of a column, or none outside the field.
fn column_index(dims: [u32; 2], x: i64, z: i64) -> Option<usize> {
    (x >= 0 && z >= 0 && x < i64::from(dims[0]) && z < i64::from(dims[1]))
        .then(|| x as usize + dims[0] as usize * z as usize)
}

impl WaterField {
    /// Creates a field of `dims` columns of `cell` metres around `center`,
    /// asking `column` for the ground and resting level at each column's
    /// world X and Z and filling each to its resting level.
    pub fn new(
        center: [f32; 2],
        cell: f32,
        dims: [u32; 2],
        mut column: impl FnMut(f32, f32) -> WaterColumn,
    ) -> Self {
        let cell = cell.max(0.05);
        let dims = [dims[0].clamp(4, 1024), dims[1].clamp(4, 1024)];
        let count = dims[0] as usize * dims[1] as usize;
        let snap = |value: f32, cells: u32| ((value / cell).round() - (cells / 2) as f32) * cell;
        let mut field = Self {
            origin: [snap(center[0], dims[0]), snap(center[1], dims[1])],
            cell,
            dims,
            bed: vec![0.0; count],
            level: vec![NO_WATER; count],
            depth: vec![0.0; count],
            flux: vec![[0.0; 4]; count],
            velocity: vec![[0.0; 2]; count],
            cells: vec![WaterCell::default(); count],
            version: 1,
            level_pull: LEVEL_PULL,
        };
        for z in 0..dims[1] {
            for x in 0..dims[0] {
                let index = (x + dims[0] * z) as usize;
                let (wx, wz) = field.position(x, z);
                let reported = column(wx, wz);
                field.bed[index] = reported.bed;
                field.level[index] = reported.level;
                field.depth[index] = (reported.level - reported.bed).max(0.0);
            }
        }
        field.export();
        field
    }

    /// World X and Z of the centre of a column.
    fn position(&self, x: u32, z: u32) -> (f32, f32) {
        (
            self.origin[0] + x as f32 * self.cell,
            self.origin[1] + z as f32 * self.cell,
        )
    }

    /// World X and Z of the centre of the first column.
    pub const fn origin(&self) -> [f32; 2] {
        self.origin
    }

    /// Side of a column in metres.
    pub const fn cell(&self) -> f32 {
        self.cell
    }

    /// Columns along X and along Z.
    pub const fn dims(&self) -> [u32; 2] {
        self.dims
    }

    /// The column that holds a world X and Z, or none outside the field.
    fn column_at(&self, x: f32, z: f32) -> Option<usize> {
        let cx = ((x - self.origin[0]) / self.cell).round() as i64;
        let cz = ((z - self.origin[1]) / self.cell).round() as i64;
        column_index(self.dims, cx, cz)
    }

    /// Whether a world X and Z lies inside the field.
    pub fn contains(&self, x: f32, z: f32) -> bool {
        self.column_at(x, z).is_some()
    }

    /// The cubic metres of water in the field.
    pub fn volume(&self) -> f64 {
        let area = f64::from(self.cell) * f64::from(self.cell);
        self.depth
            .iter()
            .map(|depth| f64::from(*depth))
            .sum::<f64>()
            * area
    }

    /// Moves the field so that it is centred on `center`, in whole columns.
    /// The columns the old and the new place share keep their water; `column`
    /// is asked for every column that is new and each is filled to its
    /// resting level. Returns whether the field moved.
    pub fn recenter(
        &mut self,
        center: [f32; 2],
        mut column: impl FnMut(f32, f32) -> WaterColumn,
    ) -> bool {
        let wanted = |value: f32, cells: u32| (value / self.cell).round() - (cells / 2) as f32;
        let shift_x =
            (wanted(center[0], self.dims[0]) - (self.origin[0] / self.cell).round()) as i64;
        let shift_z =
            (wanted(center[1], self.dims[1]) - (self.origin[1] / self.cell).round()) as i64;
        if shift_x == 0 && shift_z == 0 {
            return false;
        }
        let count = self.bed.len();
        let old = self.clone();
        self.origin = [
            old.origin[0] + shift_x as f32 * self.cell,
            old.origin[1] + shift_z as f32 * self.cell,
        ];
        for z in 0..self.dims[1] {
            for x in 0..self.dims[0] {
                let index = (x + self.dims[0] * z) as usize;
                let from = column_index(self.dims, i64::from(x) + shift_x, i64::from(z) + shift_z);
                match from.filter(|from| *from < count) {
                    Some(from) => {
                        self.bed[index] = old.bed[from];
                        self.level[index] = old.level[from];
                        self.depth[index] = old.depth[from];
                        self.flux[index] = old.flux[from];
                        self.velocity[index] = old.velocity[from];
                    }
                    None => {
                        let (wx, wz) = self.position(x, z);
                        let reported = column(wx, wz);
                        self.bed[index] = reported.bed;
                        self.level[index] = reported.level;
                        self.depth[index] = (reported.level - reported.bed).max(0.0);
                        self.flux[index] = [0.0; 4];
                        self.velocity[index] = [0.0; 2];
                    }
                }
            }
        }
        self.export();
        true
    }

    /// Sets the ground height under the column at a world X and Z, keeping
    /// the water that stands in it. Does nothing outside the field.
    pub fn set_bed(&mut self, x: f32, z: f32, bed: f32) {
        if let Some(index) = self.column_at(x, z) {
            self.bed[index] = bed;
        }
    }

    /// Adds water to the column at a world X and Z, in metres of depth;
    /// a negative amount takes water away. Does nothing outside the field.
    pub fn add_water(&mut self, x: f32, z: f32, meters: f32) {
        if let Some(index) = self.column_at(x, z) {
            self.depth[index] = (self.depth[index] + meters).max(0.0);
        }
    }

    /// Adds `meters` of depth, as if to one column, spread over the column
    /// at a world X and Z and the eight around it, most in the middle, so
    /// what pushes into the water raises a mound instead of a spike. A
    /// negative amount lowers them. Dry columns and those outside the field
    /// take none.
    pub fn displace(&mut self, x: f32, z: f32, meters: f32) {
        let cx = ((x - self.origin[0]) / self.cell).round() as i64;
        let cz = ((z - self.origin[1]) / self.cell).round() as i64;
        for dz in -1..=1_i64 {
            for dx in -1..=1_i64 {
                let Some(index) = column_index(self.dims, cx + dx, cz + dz) else {
                    continue;
                };
                if self.depth[index] <= DRY_DEPTH {
                    continue;
                }
                let share = 0.25 / (1 << (dx.abs() + dz.abs())) as f32;
                self.depth[index] = (self.depth[index] + meters * share).max(0.0);
            }
        }
    }

    /// The water at a world X and Z, or none where the field is dry or the
    /// point lies outside it.
    pub fn sample(&self, x: f32, z: f32) -> Option<WaterSample> {
        let index = self.column_at(x, z)?;
        let depth = self.depth[index];
        (depth > DRY_DEPTH).then(|| WaterSample {
            surface: self.bed[index] + depth,
            depth,
            velocity: Vec3::new(self.velocity[index][0], 0.0, self.velocity[index][1]),
        })
    }

    /// Sets how strongly a column that rests under water is held to its
    /// resting level: the share of the difference taken away each second,
    /// kept from going negative. Zero leaves the water to the pipes alone;
    /// the default, 0.3, keeps a river whose resting levels do not quite
    /// agree with each other from slowly filling its low reaches.
    pub fn set_level_pull(&mut self, per_second: f32) {
        self.level_pull = per_second.max(0.0);
    }

    /// Whether a column lies on the rim of the field.
    fn on_rim(&self, x: u32, z: u32) -> bool {
        x == 0 || z == 0 || x + 1 == self.dims[0] || z + 1 == self.dims[1]
    }

    /// Advances the water by `seconds`: every pipe is sped up by the
    /// difference of the surfaces at its ends and slowed by friction, no
    /// column gives more than it holds, the depths follow the flows, and the
    /// rim is put back to its resting level.
    pub fn step(&mut self, seconds: f32) {
        let dt = seconds.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return;
        }
        let (width, height) = (self.dims[0] as usize, self.dims[1] as usize);
        let area = self.cell * self.cell;
        let offsets: [(i64, i64); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        for z in 0..height {
            for x in 0..width {
                let index = x + width * z;
                let depth = self.depth[index];
                if depth <= DRY_DEPTH {
                    self.flux[index] = [0.0; 4];
                    continue;
                }
                let surface = self.bed[index] + depth;
                let keep = (1.0 - dt * (FRICTION + BED_FRICTION / depth.max(0.02))).max(0.0);
                let carried = depth.min(PIPE_DEPTH);
                let mut out = self.flux[index];
                let mut total = 0.0;
                for (pipe, (dx, dz)) in offsets.iter().enumerate() {
                    let Some(other) = column_index(self.dims, x as i64 + dx, z as i64 + dz) else {
                        out[pipe] = 0.0;
                        continue;
                    };
                    let drop = surface - (self.bed[other] + self.depth[other]);
                    let reach = (surface - self.bed[other]).clamp(0.0, carried);
                    out[pipe] = (out[pipe] * keep + dt * GRAVITY * reach * drop).max(0.0);
                    total += out[pipe];
                }
                let most = depth * area / dt;
                if total > most {
                    let scale = most / total;
                    for pipe in &mut out {
                        *pipe *= scale;
                    }
                }
                self.flux[index] = out;
            }
        }
        for z in 0..height {
            for x in 0..width {
                let index = x + width * z;
                let out = self.flux[index];
                let inflow = |dx: i64, dz: i64, pipe: usize| {
                    column_index(self.dims, x as i64 + dx, z as i64 + dz)
                        .map_or(0.0, |other| self.flux[other][pipe])
                };
                let from_west = inflow(-1, 0, 1);
                let from_east = inflow(1, 0, 0);
                let from_north = inflow(0, -1, 3);
                let from_south = inflow(0, 1, 2);
                let before = self.depth[index];
                let change = dt
                    * (from_west + from_east + from_north + from_south
                        - out[0]
                        - out[1]
                        - out[2]
                        - out[3])
                    / area;
                let after = (before + change).max(0.0);
                self.depth[index] = after;
                let mean = 0.5 * (before + after);
                if mean > DRY_DEPTH {
                    let across = self.cell * mean;
                    let along_x = 0.5 * (from_west - out[0] + out[1] - from_east) / across;
                    let along_z = 0.5 * (from_north - out[2] + out[3] - from_south) / across;
                    self.velocity[index] = [
                        along_x.clamp(-MAX_SPEED, MAX_SPEED),
                        along_z.clamp(-MAX_SPEED, MAX_SPEED),
                    ];
                } else {
                    self.velocity[index] = [0.0; 2];
                }
            }
        }
        let pull = (self.level_pull * dt).min(1.0);
        for z in 0..self.dims[1] {
            for x in 0..self.dims[0] {
                let index = (x + self.dims[0] * z) as usize;
                let resting = (self.level[index] - self.bed[index]).max(0.0);
                if self.on_rim(x, z) {
                    self.depth[index] = resting;
                } else if resting > 0.0 {
                    self.depth[index] += (resting - self.depth[index]) * pull;
                }
            }
        }
        self.export();
    }
    /// Writes the columns as the renderer draws them. A column deeper than
    /// [`SHALLOW_DEPTH`] carries its own surface. A shallower or dry one
    /// beside such water carries that water's surface, flat, whether its
    /// ground lies under it or above, so the surface meets a bank level
    /// instead of following a film of water up it. Any other is marked as
    /// absent, at the height of the nearest water so that the surface stays
    /// flat up to where it ends.
    fn export(&mut self) {
        let (width, height) = (self.dims[0] as usize, self.dims[1] as usize);
        for (index, cell) in self.cells.iter_mut().enumerate() {
            let depth = self.depth[index];
            *cell = if depth > SHALLOW_DEPTH {
                WaterCell {
                    surface: self.bed[index] + depth,
                    depth,
                    velocity_x: self.velocity[index][0],
                    velocity_z: self.velocity[index][1],
                }
            } else {
                WaterCell {
                    surface: self.bed[index] - 1.0,
                    depth: ABSENT_DEPTH,
                    velocity_x: 0.0,
                    velocity_z: 0.0,
                }
            };
        }
        for z in 0..height {
            for x in 0..width {
                let index = x + width * z;
                let depth = self.depth[index];
                if depth <= SHALLOW_DEPTH {
                    continue;
                }
                let surface = self.bed[index] + depth;
                for dz in -1..=1_i64 {
                    for dx in -1..=1_i64 {
                        let Some(other) = column_index(self.dims, x as i64 + dx, z as i64 + dz)
                        else {
                            continue;
                        };
                        if self.depth[other] > SHALLOW_DEPTH {
                            continue;
                        }
                        let shore = &mut self.cells[other];
                        if shore.depth <= ABSENT_DEPTH || surface < shore.surface {
                            shore.surface = surface;
                            shore.depth = surface - self.bed[other];
                        }
                    }
                }
            }
        }
        let mut carried = Vec::new();
        for z in 0..height {
            for x in 0..width {
                let index = x + width * z;
                if self.cells[index].depth > ABSENT_DEPTH {
                    continue;
                }
                let mut level: Option<f32> = None;
                for dz in -1..=1_i64 {
                    for dx in -1..=1_i64 {
                        let Some(other) = column_index(self.dims, x as i64 + dx, z as i64 + dz)
                        else {
                            continue;
                        };
                        let near = self.cells[other];
                        if near.depth > ABSENT_DEPTH {
                            level =
                                Some(level.map_or(near.surface, |least| least.min(near.surface)));
                        }
                    }
                }
                if let Some(level) = level {
                    carried.push((index, level));
                }
            }
        }
        for (index, level) in carried {
            self.cells[index].surface = level;
        }
        self.version += 1;
    }
}

/// Still water drawn beyond the simulated field.
#[derive(Clone, Debug)]
struct Backdrop {
    /// World X and Z of the centre of the first column.
    origin: [f32; 2],
    /// Side of a column in metres.
    cell: f32,
    /// Columns along X and along Z.
    dims: [u32; 2],
    /// The columns.
    cells: Vec<WaterCell>,
    /// Changes when the backdrop is replaced.
    version: u64,
}

/// The water of a stage.
#[derive(Default)]
pub struct WaterWorld {
    /// The simulated field, when the game made one.
    field: Option<WaterField>,
    /// The still water beyond it, when the game gave any.
    backdrop: Option<Backdrop>,
    /// How water looks.
    settings: WaterSettings,
    /// How many backdrops were set, so each has a version of its own.
    backdrops: u64,
}

impl WaterWorld {
    /// Creates a world with no water.
    pub fn new() -> Self {
        Self::default()
    }

    /// The simulated field.
    pub const fn field(&self) -> Option<&WaterField> {
        self.field.as_ref()
    }

    /// The simulated field, mutably.
    pub const fn field_mut(&mut self) -> Option<&mut WaterField> {
        self.field.as_mut()
    }

    /// Replaces the simulated field; `None` removes it.
    pub fn set_field(&mut self, field: Option<WaterField>) {
        self.field = field;
    }

    /// Sets the still water drawn beyond the simulated field: `dims` columns
    /// of `cell` metres, the first centred on `origin`, asked of `column` at
    /// each column's world X and Z. A column whose level is below its ground
    /// still carries the level, so the surface meets the shore where the
    /// ground rises through it; one with [`NO_WATER`] is not drawn.
    pub fn set_backdrop(
        &mut self,
        origin: [f32; 2],
        cell: f32,
        dims: [u32; 2],
        mut column: impl FnMut(f32, f32) -> WaterColumn,
    ) {
        let dims = [dims[0].clamp(2, 2048), dims[1].clamp(2, 2048)];
        let mut cells = Vec::with_capacity(dims[0] as usize * dims[1] as usize);
        for z in 0..dims[1] {
            for x in 0..dims[0] {
                let reported = column(origin[0] + x as f32 * cell, origin[1] + z as f32 * cell);
                let absent = reported.level <= NO_WATER * 0.5;
                cells.push(WaterCell {
                    surface: if absent {
                        reported.bed - 1.0
                    } else {
                        reported.level
                    },
                    depth: if absent {
                        ABSENT_DEPTH
                    } else {
                        (reported.level - reported.bed).max(ABSENT_DEPTH * 0.2)
                    },
                    velocity_x: 0.0,
                    velocity_z: 0.0,
                });
            }
        }
        self.backdrops += 1;
        self.backdrop = Some(Backdrop {
            origin,
            cell,
            dims,
            cells,
            version: self.backdrops,
        });
    }

    /// Removes the still water beyond the simulated field.
    pub fn clear_backdrop(&mut self) {
        self.backdrop = None;
    }

    /// How water looks.
    pub const fn settings(&self) -> &WaterSettings {
        &self.settings
    }

    /// How water looks, mutably.
    pub const fn settings_mut(&mut self) -> &mut WaterSettings {
        &mut self.settings
    }

    /// The water at a world X and Z: the simulated field's inside it, the
    /// backdrop's still water beyond, none where there is no water.
    pub fn sample(&self, x: f32, z: f32) -> Option<WaterSample> {
        if let Some(field) = &self.field
            && field.contains(x, z)
        {
            return field.sample(x, z);
        }
        let backdrop = self.backdrop.as_ref()?;
        let cx = ((x - backdrop.origin[0]) / backdrop.cell).round() as i64;
        let cz = ((z - backdrop.origin[1]) / backdrop.cell).round() as i64;
        let cell = backdrop.cells[column_index(backdrop.dims, cx, cz)?];
        (cell.depth > DRY_DEPTH).then_some(WaterSample {
            surface: cell.surface,
            depth: cell.depth,
            velocity: Vec3::ZERO,
        })
    }

    /// Advances the simulated field by `seconds`.
    pub fn step(&mut self, seconds: f32) {
        if let Some(field) = &mut self.field {
            field.step(seconds);
        }
    }

    /// The water patches as a frame borrows them.
    pub(crate) fn frame(&self) -> Vec<WaterPatch<'_>> {
        let mut patches = Vec::new();
        if let Some(field) = &self.field {
            patches.push(WaterPatch {
                key: FIELD_KEY,
                version: field.version,
                origin: field.origin,
                cell: field.cell,
                dims: field.dims,
                cells: &field.cells,
            });
        }
        if let Some(backdrop) = &self.backdrop {
            patches.push(WaterPatch {
                key: BACKDROP_KEY,
                version: backdrop.version,
                origin: backdrop.origin,
                cell: backdrop.cell,
                dims: backdrop.dims,
                cells: &backdrop.cells,
            });
        }
        patches
    }
}

/// What the water does to a body at one sampled voxel, and what the voxel
/// does to the water.
struct Push {
    /// The weight of the water the voxel displaces, in newtons, upwards.
    lift: f32,
    /// The drag per metre a second of slip, in newton seconds per metre.
    drag: f32,
    /// The velocity of the water past the voxel.
    slip: Vec3,
    /// Where the forces act.
    at: Vec3,
    /// Metres of depth the voxel adds to the water column it is in this
    /// step, by pushing into the surface; negative when it leaves.
    pour: f32,
}

impl Stage {
    /// The water.
    pub const fn water(&self) -> &WaterWorld {
        &self.water
    }

    /// The water, mutably.
    pub const fn water_mut(&mut self) -> &mut WaterWorld {
        &mut self.water
    }

    /// What the water and one dynamic voxel body do to each other over a
    /// step of `seconds`: for a sample of the body's solid voxels under the
    /// surface, the weight of the water each displaces, the drag towards the
    /// water's own velocity, and the water a voxel crossing the surface
    /// pushes aside or lets back.
    fn water_pushes(
        &self,
        grid: voxel_slot::Handle,
        rigid: voxel_slot::Handle,
        seconds: f32,
    ) -> Vec<Push> {
        let column = self.water.field.as_ref().map_or(1.0, WaterField::cell);
        let mut pushes = Vec::new();
        let Some(entry) = self.grids.get(grid) else {
            return pushes;
        };
        let Some(body) = self.sim.world.find_rigid_body(rigid_of(rigid)) else {
            return pushes;
        };
        if body.sleeping() {
            return pushes;
        }
        let dims = entry.grid.dims();
        let pose = *entry.grid.transform();
        let size = VOXEL_SIZE_METERS;
        let middle = pose
            .transform_point(Vec3::new(dims.x as f32, dims.y as f32, dims.z as f32) * (size * 0.5));
        let reach = (dims.x.max(dims.y).max(dims.z)) as f32 * size;
        let Some(near) = self.water.sample(middle.x, middle.z) else {
            return pushes;
        };
        if middle.y - reach > near.surface {
            return pushes;
        }
        let stride = dims
            .x
            .max(dims.y)
            .max(dims.z)
            .div_ceil(BUOYANCY_SAMPLES)
            .max(1);
        let block = stride as f32 * size;
        let volume = block * block * block;
        let centre = body.world_center_of_mass();
        let (linear, angular) = (body.linear_velocity(), body.angular_velocity());
        let cells = entry.grid.cells();
        for z in (0..dims.z).step_by(stride as usize) {
            for y in (0..dims.y).step_by(stride as usize) {
                for x in (0..dims.x).step_by(stride as usize) {
                    let at = [
                        (x + stride / 2).min(dims.x - 1),
                        (y + stride / 2).min(dims.y - 1),
                        (z + stride / 2).min(dims.z - 1),
                    ];
                    let index = at[0] as usize
                        + dims.x as usize * (at[1] as usize + dims.y as usize * at[2] as usize);
                    let id = cells.get(index).copied().unwrap_or(0);
                    if id == 0 {
                        continue;
                    }
                    let point = pose.transform_point(
                        Vec3::new(at[0] as f32 + 0.5, at[1] as f32 + 0.5, at[2] as f32 + 0.5)
                            * size,
                    );
                    let Some(water) = self.water.sample(point.x, point.z) else {
                        continue;
                    };
                    let moving = linear + angular.cross(point - centre);
                    let bottom = point.y - block * 0.5;
                    let under = ((water.surface - bottom) / block).clamp(0.0, 1.0);
                    if under <= 0.0 {
                        continue;
                    }
                    let ahead =
                        ((water.surface - (bottom + moving.y * seconds)) / block).clamp(0.0, 1.0);
                    let wake = water.surface - point.y < WAKE_DEPTH
                        && water.depth > WAKE_WATER
                        && moving.y.abs() > WAKE_SPEED;
                    let pour = if wake {
                        WAKE_GAIN * block * block * -moving.y * seconds / (column * column)
                    } else {
                        0.0
                    };
                    let full = WATER_DENSITY * volume;
                    pushes.push(Push {
                        lift: full * ahead * GRAVITY,
                        drag: DRAG * full * under.max(SURFACE_DRAG),
                        slip: water.velocity - moving,
                        at: point,
                        pour,
                    });
                }
            }
        }
        pushes
    }

    /// Steps the water and couples it with the dynamic voxel bodies, in
    /// handle order, for the physics step about to run. A body is lifted by
    /// no more than [`MAX_LIFT`] times its weight and dragged by no more than
    /// takes half its slip away in the step, so a body far lighter than water
    /// settles on the surface instead of being thrown off it, and what
    /// crosses the surface raises or lowers the water there, which spreads
    /// as waves.
    pub(crate) fn step_water(&mut self, seconds: f32) {
        self.water.step(seconds);
        if self.water.field.is_none() && self.water.backdrop.is_none() {
            return;
        }
        let mut bodies: Vec<(voxel_slot::Handle, voxel_slot::Handle)> = self
            .sim
            .table
            .handles()
            .iter()
            .filter_map(|handle| self.sim.table.get(*handle))
            .filter(|body| body.kind == BodyKind::Dynamic && body.rigid.is_valid())
            .map(|body| (body.grid, body.rigid))
            .collect();
        bodies.sort_by_key(|(_, rigid)| rigid.index);
        for (grid, rigid) in bodies {
            let pushes = self.water_pushes(grid, rigid, seconds);
            if pushes.is_empty() {
                continue;
            }
            let handle = rigid_of(rigid);
            if !self.sim.world.has_rigid_body(handle) {
                continue;
            }
            let body = self.sim.world.rigid_body_mut(handle);
            let weight = body.mass() * GRAVITY;
            let lift: f32 = pushes.iter().map(|push| push.lift).sum();
            let sunk = lift < SINKING_SHARE * weight;
            let still = body.linear_velocity().length() < RESTING_SPEED
                && body.angular_velocity().length() < RESTING_SPEED * 4.0;
            if sunk && still {
                continue;
            }
            let lift_scale = (MAX_LIFT * weight / lift.max(1e-6)).min(1.0);
            let drag: f32 = pushes.iter().map(|push| push.drag).sum();
            let most_drag = MAX_DRAG * body.mass() / seconds.max(1e-4);
            let drag_scale = (most_drag / drag.max(1e-6)).min(1.0);
            for push in &pushes {
                let force = Vec3::new(0.0, push.lift * lift_scale, 0.0)
                    + push.slip * (push.drag * drag_scale);
                body.apply_force(force, push.at);
            }
            let poured: f32 = pushes.iter().map(|push| push.pour.abs()).sum();
            let pour_scale = (MAX_POUR / poured.max(1e-6)).min(1.0);
            if let Some(field) = &mut self.water.field {
                for push in pushes.iter().filter(|push| push.pour != 0.0) {
                    field.displace(push.at.x, push.at.z, push.pour * pour_scale);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field of 16 by 16 columns of 0.5 m over ground of height `bed(x, z)`
    /// with no resting water.
    fn dry_field(bed: impl Fn(f32, f32) -> f32) -> WaterField {
        WaterField::new([0.0, 0.0], 0.5, [16, 16], |x, z| WaterColumn {
            bed: bed(x, z),
            level: NO_WATER,
        })
    }

    #[test]
    fn water_poured_on_flat_ground_spreads_and_keeps_its_volume() {
        let mut field = dry_field(|x, z| {
            if x.abs() > 3.0 || z.abs() > 3.0 {
                5.0
            } else {
                0.0
            }
        });
        field.add_water(0.0, 0.0, 2.0);
        let poured = field.volume();
        for _ in 0..240 {
            field.step(1.0 / 60.0);
        }
        let spread = field.sample(1.5, 0.0).map_or(0.0, |water| water.depth);
        assert!(spread > 0.005, "{spread}");
        let middle = field.sample(0.0, 0.0).map_or(0.0, |water| water.depth);
        assert!(middle < 0.5, "{middle}");
        assert!((field.volume() - poured).abs() < poured * 1e-3);
    }

    #[test]
    fn water_runs_downhill_and_gathers_in_the_hollow() {
        let mut field = dry_field(|x, _| (x.abs() * 0.5).min(1.5));
        field.add_water(2.0, 0.0, 1.0);
        for _ in 0..900 {
            field.step(1.0 / 60.0);
        }
        let hollow = field.sample(0.0, 0.0).map_or(0.0, |water| water.depth);
        let slope = field.sample(2.0, 0.0).map_or(0.0, |water| water.depth);
        assert!(hollow > slope, "{hollow} {slope}");
        assert!(hollow > 0.01, "{hollow}");
    }

    #[test]
    fn the_rim_feeds_a_field_from_its_resting_level() {
        let mut field = WaterField::new([0.0, 0.0], 0.5, [16, 16], |x, _| WaterColumn {
            bed: 0.0,
            level: if x < -3.4 { 1.0 } else { NO_WATER },
        });
        for _ in 0..600 {
            field.step(1.0 / 60.0);
        }
        let inside = field.sample(0.0, 0.0).map_or(0.0, |water| water.depth);
        assert!(inside > 0.02, "{inside}");
        let source = field.sample(-4.0, 0.0).map_or(0.0, |water| water.depth);
        assert!((source - 1.0).abs() < 1e-6, "{source}");
    }

    #[test]
    fn recentring_keeps_the_water_the_two_places_share() {
        let mut field = dry_field(|_, _| 0.0);
        field.add_water(1.0, 1.0, 0.7);
        let moved = field.recenter([2.0, 0.0], |_, _| WaterColumn {
            bed: 0.0,
            level: 0.25,
        });
        assert!(moved);
        assert_eq!(field.sample(1.0, 1.0).map(|water| water.depth), Some(0.7));
        let fresh = field.sample(5.5, 0.0).map(|water| water.depth);
        assert_eq!(fresh, Some(0.25));
        assert!(!field.recenter([2.1, 0.1], |_, _| WaterColumn {
            bed: 0.0,
            level: 0.0
        }));
    }

    #[test]
    fn a_world_reads_the_backdrop_beyond_the_field() {
        let mut world = WaterWorld::new();
        world.set_backdrop([-40.0, -40.0], 8.0, [11, 11], |x, _| WaterColumn {
            bed: -2.0,
            level: if x > 20.0 { NO_WATER } else { 0.0 },
        });
        assert_eq!(world.sample(-30.0, 0.0).map(|water| water.depth), Some(2.0));
        assert_eq!(world.sample(40.0, 0.0), None);
        assert_eq!(world.frame().len(), 1);
    }
}
