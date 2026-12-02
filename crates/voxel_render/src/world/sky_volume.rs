//! The sky light volume: how much of the sky's ambient light reaches each
//! point around the camera, straight from the sky or bounced off the world.
//! Every pass that adds ambient light reads it, so a cave is dark and an
//! overhang dim wherever the light is asked for: on a surface, in fog, on a
//! particle or in a reflection.
//!
//! The volume is cascades of cells centred on the camera, each of the same
//! number of cells and four times the cell size of the one before. The cells
//! live in one storage buffer and are addressed by their world coordinates
//! wrapped to the size of a cascade, so moving the camera moves no data: the
//! cells that enter a cascade are traced at once, and every frame a share of
//! the cells of each cascade is traced again.
//! A cell of a fine cascade traces short rays and reads the next cascade where
//! they end, so only the last cascade traces as far as the sky. Every cell
//! traces the same fixed directions, so the volume holds no noise. Light also
//! spreads from cell to cell in a pass that traces nothing and covers every
//! cell every frame, so it crosses a cell a frame however seldom a cell is
//! traced.

use bytemuck::{Pod, Zeroable};
use voxel_math::Vec3;

use crate::device::Gpu;
use crate::uniforms::SkyState;
use crate::world::layout::{layout, uniform_buffer};
use crate::world::shader::{FRAME, SKY_LIGHT, TRACE, module};

/// Cascades of the volume; the length of `sky_base` in `frame.wgsl` and of
/// the parts of `SkyPass` in `sky_update.wgsl`.
pub const CASCADES: usize = 3;

/// Cells of a cascade along each axis, powers of two; `SKY_DIMS` in `sky_light.wgsl`.
pub const DIMS: [i32; 3] = [64, 32, 64];

/// The edge of a cell of the finest cascade in metres.
pub const CELL_METERS: f32 = 0.5;

/// How many times larger the cells of a cascade are than those of the one before.
const CASCADE_SCALE: i32 = 4;

/// The side of the block of cells of each cascade of which one cell is updated
/// per frame, so every cell of the cascade is updated once in that many frames
/// cubed. The finest cascade is where the player digs and is given the most
/// updates.
const STRIDES: [u32; CASCADES] = [2, 4, 4];

/// Cells a cascade moves by at a time, a multiple of every stride, so a cell
/// keeps the frame it is updated in.
const SNAP_CELLS: i32 = 4;

/// Threads along the y and z sides of a workgroup of the update, each a cell.
/// Along x each thread traces one ray and a workgroup is as wide as a cell has
/// rays, so it is one cell wide there.
const GROUP_SIDE: u32 = 2;

/// Bytes between the parameter blocks of two dispatches, the largest uniform
/// offset alignment a device may ask for.
const PARAMS_STRIDE: u64 = 256;

/// Threads along each side of a workgroup of the spread, each a cell.
const SPREAD_SIDE: u32 = 4;

/// Dispatches one frame records at most: a slab of entering cells per axis of
/// each cascade, the cells the world changed around, the update of them all
/// and the spread over them all.
const MAX_DISPATCHES: u64 = CASCADES as u64 * 3 + 3;

/// Cells of the finest cascade a frame traces again at most because the world
/// changed around them; a larger change is left to the rolling update.
const DIRTY_CELL_LIMIT: u64 = 4096;

/// The furthest cell coordinate a cascade is placed at, which keeps cell
/// arithmetic far from overflow wherever the camera is.
const CELL_LIMIT: f32 = 1.0e9;

/// A box of cells of one cascade that a dispatch traces, as `SkyPart` in the
/// shader: the cells `min + thread * stride + phase` of `size` threads.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
struct Part {
    /// The world cell coordinates of the first cell.
    min: [i32; 3],
    /// The cascade.
    cascade: u32,
    /// The cells traced along each axis.
    size: [u32; 3],
    /// Cells between two traced cells.
    stride: u32,
    /// Cells added to every traced cell.
    phase: [i32; 3],
    /// Padding to 48 bytes.
    padding: u32,
}

/// The block one dispatch reads, as `SkyPass` in the shader: its parts are
/// stacked along z, each from a whole workgroup on.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
struct PassParams {
    /// The parts; those past `count` are unused.
    parts: [Part; CASCADES],
    /// The parts in use.
    count: u32,
    /// One when the cells enter the volume and hold nothing around them yet.
    fresh: u32,
    /// One when the pass spreads light between cells and traces nothing; the
    /// shader does not read it, it picks the pipeline.
    spread: u32,
    /// Padding to 160 bytes.
    padding: u32,
}

impl PassParams {
    /// A pass that traces `parts`, at most one per cascade.
    fn of(parts: &[Part], fresh: bool) -> Self {
        let mut pass = Self {
            count: parts.len().min(CASCADES) as u32,
            fresh: u32::from(fresh),
            ..Self::default()
        };
        for (slot, part) in pass.parts.iter_mut().zip(parts) {
            *slot = *part;
        }
        pass
    }

    /// The pass that spreads light over every cell of the cascades at `bases`.
    fn spread_over(bases: [[i32; 3]; CASCADES]) -> Self {
        let mut pass = Self {
            count: CASCADES as u32,
            spread: 1,
            ..Self::default()
        };
        for (cascade, part) in pass.parts.iter_mut().enumerate() {
            *part = Part {
                min: bases[cascade],
                cascade: cascade as u32,
                size: DIMS.map(|dim| dim as u32),
                stride: 1,
                phase: [0; 3],
                padding: 0,
            };
        }
        pass
    }

    /// The workgroups that cover the pass: as wide and high as its largest
    /// part, and as deep as all of them together. A tracing pass has a
    /// workgroup per cell along x, the spread one per [`SPREAD_SIDE`] cells.
    fn groups(&self) -> [u32; 3] {
        let parts = &self.parts[..self.count as usize];
        let most = |axis: usize| parts.iter().map(|part| part.size[axis]).max().unwrap_or(0);
        let (across, side) = if self.spread == 1 {
            (most(0).div_ceil(SPREAD_SIDE), SPREAD_SIDE)
        } else {
            (most(0), GROUP_SIDE)
        };
        [
            across,
            most(1).div_ceil(side),
            parts.iter().map(|part| part.size[2].div_ceil(side)).sum(),
        ]
    }
}

/// A box of cells of a cascade, in world cell coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slab {
    /// The lowest cell of each axis.
    min: [i32; 3],
    /// The cells along each axis.
    size: [u32; 3],
}

impl Slab {
    /// The box from `min` inclusive to `max` exclusive.
    fn between(min: [i32; 3], max: [i32; 3]) -> Self {
        Self {
            min,
            size: [0, 1, 2].map(|axis| (max[axis] - min[axis]).max(0) as u32),
        }
    }
}

/// One recorded dispatch: its parameter slot, its workgroups and its pipeline.
#[derive(Clone, Copy, Debug)]
struct Step {
    /// Whether it spreads light rather than traces cells.
    spread: bool,
    /// The parameter slot.
    slot: u32,
    /// The workgroups along each axis.
    groups: [u32; 3],
}

/// The edge of a cell of `cascade` in metres.
fn cell_size(cascade: usize) -> f32 {
    CELL_METERS * CASCADE_SCALE.pow(cascade as u32) as f32
}

/// The lowest cell of `cascade` when the volume is centred on `center`, a
/// multiple of [`SNAP_CELLS`] on every axis.
fn cascade_base(center: Vec3, cascade: usize) -> [i32; 3] {
    let cell = cell_size(cascade);
    let axis = |value: f32, dim: i32| {
        let middle = (value / cell).floor().clamp(-CELL_LIMIT, CELL_LIMIT) as i32;
        (middle - dim / 2).div_euclid(SNAP_CELLS) * SNAP_CELLS
    };
    [
        axis(center.x, DIMS[0]),
        axis(center.y, DIMS[1]),
        axis(center.z, DIMS[2]),
    ]
}

/// The cells of a cascade at `base` that it did not hold at `previous`, as at
/// most one slab per axis; all of it when it held none of them.
fn entering_cells(previous: Option<[i32; 3]>, base: [i32; 3]) -> Vec<Slab> {
    let mut min = base;
    let mut max = [0, 1, 2].map(|axis| base[axis] + DIMS[axis]);
    let whole = Slab::between(min, max);
    let Some(previous) = previous else {
        return vec![whole];
    };
    let moved = [0, 1, 2].map(|axis| i64::from(base[axis]) - i64::from(previous[axis]));
    if (0..3).any(|axis| moved[axis].abs() >= i64::from(DIMS[axis])) {
        return vec![whole];
    }
    let mut slabs = Vec::new();
    for axis in 0..3 {
        let shift = moved[axis] as i32;
        if shift == 0 {
            continue;
        }
        let mut slab_min = min;
        let mut slab_max = max;
        if shift > 0 {
            slab_min[axis] = max[axis] - shift;
            max[axis] = slab_min[axis];
        } else {
            slab_max[axis] = min[axis] - shift;
            min[axis] = slab_max[axis];
        }
        slabs.push(Slab::between(slab_min, slab_max));
    }
    slabs
}

/// The cells of the finest cascade at `base` within a cell of the world
/// bounds `changed`, lowest corner then highest: the cells whose light a hole
/// blown into a wall there changes most. None when the bounds lie outside the
/// cascade or cover more than [`DIRTY_CELL_LIMIT`] cells.
fn dirty_cells(base: [i32; 3], changed: [Vec3; 2]) -> Option<Slab> {
    let cell = cell_size(0);
    let low = changed[0].to_array();
    let high = changed[1].to_array();
    let mut min = [0; 3];
    let mut max = [0; 3];
    for axis in 0..3 {
        let first = (low[axis] / cell).floor().clamp(-CELL_LIMIT, CELL_LIMIT) as i32 - 1;
        let last = (high[axis] / cell).floor().clamp(-CELL_LIMIT, CELL_LIMIT) as i32 + 2;
        min[axis] = first.max(base[axis]);
        max[axis] = last.min(base[axis] + DIMS[axis]);
    }
    let slab = Slab::between(min, max);
    let cells: u64 = slab.size.iter().map(|&side| u64::from(side)).product();
    (cells > 0 && cells <= DIRTY_CELL_LIMIT).then_some(slab)
}

/// The part that updates the share of `cascade` at `base` that frame `frame`
/// is due: one cell of every block of the cascade's stride.
fn update_part(cascade: usize, base: [i32; 3], frame: u32) -> Part {
    let stride = STRIDES[cascade];
    let phases = stride * stride * stride;
    let phase = frame % phases;
    Part {
        min: base,
        cascade: cascade as u32,
        size: DIMS.map(|dim| dim as u32 / stride),
        stride,
        phase: [
            phase % stride,
            phase / stride % stride,
            phase / (stride * stride),
        ]
        .map(|offset| offset as i32),
        padding: 0,
    }
}

/// The blocks of the dispatches of frame `frame` for cascades at `bases` that
/// were at `previous`: a fresh trace of the cells that entered each cascade,
/// the coarsest cascade first, since each cascade reads the one after it, then
/// the cells of the finest cascade the world `changed` around, if any, then
/// one update of the frame's share of every cascade, then the spread.
fn frame_passes(
    previous: Option<[[i32; 3]; CASCADES]>,
    bases: [[i32; 3]; CASCADES],
    frame: u32,
    changed: Option<[Vec3; 2]>,
) -> Vec<PassParams> {
    let mut passes = Vec::new();
    for cascade in (0..CASCADES).rev() {
        let before = previous.map(|previous| previous[cascade]);
        for slab in entering_cells(before, bases[cascade]) {
            let part = Part {
                min: slab.min,
                cascade: cascade as u32,
                size: slab.size,
                stride: 1,
                phase: [0; 3],
                padding: 0,
            };
            passes.push(PassParams::of(&[part], true));
        }
    }
    if let Some(slab) = changed.and_then(|changed| dirty_cells(bases[0], changed)) {
        let part = Part {
            min: slab.min,
            cascade: 0,
            size: slab.size,
            stride: 1,
            phase: [0; 3],
            padding: 0,
        };
        passes.push(PassParams::of(&[part], false));
    }
    let mut update = [Part::default(); CASCADES];
    for (cascade, part) in update.iter_mut().enumerate() {
        *part = update_part(cascade, bases[cascade], frame);
    }
    passes.push(PassParams::of(&update, false));
    passes.push(PassParams::spread_over(bases));
    passes
}

/// The cells of the sky light volume and the pass that keeps them current.
pub struct SkyVolume {
    /// The cells of every cascade, a word each.
    cells: wgpu::Buffer,
    /// Traces cells.
    pipeline: wgpu::ComputePipeline,
    /// Spreads light between cells.
    spread: wgpu::ComputePipeline,
    /// The dispatch parameters, one block every [`PARAMS_STRIDE`] bytes.
    params: wgpu::Buffer,
    /// The group over the parameters.
    group: wgpu::BindGroup,
    /// Where each cascade was placed in the last frame; none while the volume is off.
    bases: Option<[[i32; 3]; CASCADES]>,
    /// Frames the volume has been updated in.
    frame: u32,
    /// The dispatches the frame being recorded runs.
    steps: Vec<Step>,
}

impl SkyVolume {
    /// Builds the update pass over the frame group's layout, with every cell unknown.
    pub fn new(gpu: &Gpu, frame_layout: &wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let cascade_cells: u64 = DIMS.iter().map(|&dim| dim as u64).product();
        let cells = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky light cells"),
            size: cascade_cells * CASCADES as u64 * 8,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let pass_layout = layout(
            device,
            "sky light",
            &[wgpu::BindGroupLayoutEntry {
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(size_of::<PassParams>() as u64),
                },
                ..uniform_buffer(0, wgpu::ShaderStages::COMPUTE)
            }],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky light"),
            bind_group_layouts: &[Some(frame_layout), Some(&pass_layout)],
            immediate_size: 0,
        });
        let shader = module(
            device,
            "sky light",
            &[
                FRAME,
                TRACE,
                SKY_LIGHT,
                include_str!("../shaders/sky_update.wgsl"),
            ],
        );
        let entry = |name: &'static str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("sky light"),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(name),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let pipeline = entry("main");
        let spread = entry("spread");
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky light params"),
            size: PARAMS_STRIDE * MAX_DISPATCHES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky light"),
            layout: &pass_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &params,
                    offset: 0,
                    size: wgpu::BufferSize::new(size_of::<PassParams>() as u64),
                }),
            }],
        });
        Self {
            cells,
            pipeline,
            spread,
            params,
            group,
            bases: None,
            frame: 0,
            steps: Vec::new(),
        }
    }

    /// The buffer the frame group binds.
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.cells
    }

    /// Plans the frame's work for a volume centred on `center` and writes
    /// what the pass reads; without a centre the volume is off, and the next
    /// frame that has one traces all of it afresh. `changed` is the world
    /// bounds of what the world volume patched this frame, whose surroundings
    /// are traced again at once instead of when their turn comes. Returns what
    /// the shaders are told of the volume.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        center: Option<Vec3>,
        changed: Option<[Vec3; 2]>,
    ) -> SkyState {
        self.steps.clear();
        let Some(center) = center else {
            self.bases = None;
            return SkyState::default();
        };
        let mut bases = [[0; 3]; CASCADES];
        for (cascade, base) in bases.iter_mut().enumerate() {
            *base = cascade_base(center, cascade);
        }
        for block in frame_passes(self.bases, bases, self.frame, changed) {
            let slot = self.steps.len() as u32;
            gpu.queue.write_buffer(
                &self.params,
                u64::from(slot) * PARAMS_STRIDE,
                bytemuck::bytes_of(&block),
            );
            self.steps.push(Step {
                spread: block.spread == 1,
                slot,
                groups: block.groups(),
            });
        }
        self.bases = Some(bases);
        self.frame = self.frame.wrapping_add(1);
        SkyState {
            cascades: CASCADES as u32,
            cell: CELL_METERS,
            bases,
        }
    }

    /// Records the frame's work as one compute pass: the cells that entered
    /// the cascades, then the update, then the spread.
    pub fn record(&self, encoder: &mut wgpu::CommandEncoder, frame: &wgpu::BindGroup) {
        if self.steps.is_empty() {
            return;
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("sky light"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, frame, &[]);
        for step in &self.steps {
            pass.set_pipeline(if step.spread {
                &self.spread
            } else {
                &self.pipeline
            });
            pass.set_bind_group(1, &self.group, &[step.slot * PARAMS_STRIDE as u32]);
            pass.dispatch_workgroups(step.groups[0], step.groups[1], step.groups[2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cells of `slabs`, each listed once.
    fn cells_of(slabs: &[Slab]) -> Vec<[i32; 3]> {
        let mut cells = Vec::new();
        for slab in slabs {
            for z in 0..slab.size[2] as i32 {
                for y in 0..slab.size[1] as i32 {
                    for x in 0..slab.size[0] as i32 {
                        cells.push([slab.min[0] + x, slab.min[1] + y, slab.min[2] + z]);
                    }
                }
            }
        }
        cells
    }

    /// The cells `part` traces.
    fn traced(part: &Part) -> Vec<[i32; 3]> {
        let mut cells = Vec::new();
        for z in 0..part.size[2] as i32 {
            for y in 0..part.size[1] as i32 {
                for x in 0..part.size[0] as i32 {
                    let thread = [x, y, z];
                    cells.push([0, 1, 2].map(|axis| {
                        part.min[axis] + thread[axis] * part.stride as i32 + part.phase[axis]
                    }));
                }
            }
        }
        cells
    }

    /// Whether `cell` lies in the cascade at `base`.
    fn holds(base: [i32; 3], cell: [i32; 3]) -> bool {
        (0..3).all(|axis| cell[axis] >= base[axis] && cell[axis] < base[axis] + DIMS[axis])
    }

    /// A cascade is centred on the camera and placed on whole snaps.
    #[test]
    fn cascade_is_centred_on_snapped_cells() {
        for cascade in 0..CASCADES {
            let center = Vec3::new(13.3, -7.9, 250.1);
            let base = cascade_base(center, cascade);
            let cell = cell_size(cascade);
            for (axis, value) in [center.x, center.y, center.z].into_iter().enumerate() {
                assert_eq!(base[axis].rem_euclid(SNAP_CELLS), 0);
                let low = base[axis] as f32 * cell;
                let high = (base[axis] + DIMS[axis]) as f32 * cell;
                let middle = (low + high) * 0.5;
                assert!((value - middle).abs() <= SNAP_CELLS as f32 * cell);
            }
        }
    }

    /// A camera at a position no cell coordinate can express places the
    /// cascades without overflow.
    #[test]
    fn cascade_survives_extreme_positions() {
        let far = Vec3::new(f32::MAX, f32::MIN, f32::NAN);
        for cascade in 0..CASCADES {
            let base = cascade_base(far, cascade);
            assert!(base.iter().all(|value| value.rem_euclid(SNAP_CELLS) == 0));
        }
    }

    /// A volume that was off traces every cell.
    #[test]
    fn first_frame_enters_every_cell() {
        let slabs = entering_cells(None, [-32, -16, -32]);
        assert_eq!(slabs.len(), 1);
        assert_eq!(slabs[0].min, [-32, -16, -32]);
        assert_eq!(slabs[0].size, [64, 32, 64]);
    }

    /// A cascade that did not move traces nothing afresh.
    #[test]
    fn still_cascade_enters_nothing() {
        assert!(entering_cells(Some([4, 6, -8]), [4, 6, -8]).is_empty());
    }

    /// A cascade that moved traces exactly the cells it did not hold, once each.
    #[test]
    fn moved_cascade_enters_the_new_cells_once() {
        let previous = [0, 0, 0];
        for base in [[2, 0, 0], [-4, 2, 0], [6, -2, 4], [0, 0, -62], [-2, -30, 2]] {
            let mut entered = cells_of(&entering_cells(Some(previous), base));
            let count = entered.len();
            entered.sort_unstable();
            entered.dedup();
            assert_eq!(entered.len(), count);
            assert!(
                entered
                    .iter()
                    .all(|&cell| holds(base, cell) && !holds(previous, cell))
            );
            let total: i64 = DIMS.iter().map(|&dim| i64::from(dim)).product();
            let kept: i64 = (0..3)
                .map(|axis| i64::from(DIMS[axis] - (base[axis] - previous[axis]).abs()))
                .product();
            assert_eq!(count as i64, total - kept);
        }
    }

    /// A cascade that jumped past its own size traces every cell.
    #[test]
    fn jumped_cascade_enters_every_cell() {
        let slabs = entering_cells(Some([0, 0, 0]), [0, 32, 0]);
        assert_eq!(slabs.len(), 1);
        assert_eq!(slabs[0].size, [64, 32, 64]);
    }

    /// Over one round of frames the update visits every cell of a cascade once.
    #[test]
    fn update_visits_every_cell_each_round() {
        let base = [-32, -16, -32];
        for (cascade, stride) in STRIDES.into_iter().enumerate() {
            assert_eq!(SNAP_CELLS as u32 % stride, 0);
            let mut visited = Vec::new();
            for frame in 0..stride * stride * stride {
                visited.extend(traced(&update_part(cascade, base, frame)));
            }
            let count = visited.len();
            visited.sort_unstable();
            visited.dedup();
            assert_eq!(visited.len(), count);
            assert_eq!(count as i32, DIMS.iter().product::<i32>());
            assert!(visited.iter().all(|&cell| holds(base, cell)));
        }
    }

    /// The first frame traces every cascade afresh, the coarsest first, then
    /// updates them all in one dispatch and spreads over them all in another.
    #[test]
    fn first_frame_traces_coarse_cascades_first() {
        let bases = [[0; 3]; CASCADES];
        let passes = frame_passes(None, bases, 0, None);
        assert_eq!(passes.len(), CASCADES + 2);
        for (order, pass) in passes[..CASCADES].iter().enumerate() {
            assert_eq!((pass.count, pass.fresh, pass.spread), (1, 1, 0));
            assert_eq!(pass.parts[0].cascade as usize, CASCADES - 1 - order);
            assert_eq!(pass.groups(), [64, 16, 32]);
        }
        let update = passes[CASCADES];
        assert_eq!(
            (update.count, update.fresh, update.spread),
            (CASCADES as u32, 0, 0)
        );
        let spread = passes[CASCADES + 1];
        assert_eq!((spread.count, spread.spread), (CASCADES as u32, 1));
        assert_eq!(spread.groups(), [16, 8, 16 * CASCADES as u32]);
    }

    /// A frame in which no cascade moved runs the update and the spread alone,
    /// within the dispatches the parameter buffer holds, and the workgroups of
    /// the update cover every part stacked along z.
    #[test]
    fn still_frame_runs_one_update() {
        let bases = [[4, 8, -12]; CASCADES];
        let passes = frame_passes(Some(bases), bases, 5, None);
        assert_eq!(passes.len(), 2);
        let update = passes[0];
        let groups = update.groups();
        let depth: u32 = update
            .parts
            .iter()
            .map(|part| part.size[2].div_ceil(GROUP_SIDE))
            .sum();
        assert_eq!(groups[2], depth);
        for part in &update.parts {
            assert!(part.size[0] <= groups[0]);
            assert!(part.size[1] <= groups[1] * GROUP_SIDE);
        }
        let moved = [[0; 3]; CASCADES].map(|base: [i32; 3]| base.map(|cell| cell + 4));
        let hole = [Vec3::new(2.1, 2.1, 2.1), Vec3::new(3.4, 3.4, 3.4)];
        let most = frame_passes(Some([[0; 3]; CASCADES]), moved, 0, Some(hole));
        assert!(most.len() as u64 <= MAX_DISPATCHES);
    }

    /// A change of the world is traced again at once in the cells of the
    /// finest cascade around it, before the update, unless it lies outside
    /// the cascade or is too large.
    #[test]
    fn changed_world_traces_the_cells_around_it() {
        let bases = [[0; 3]; CASCADES];
        let hole = [Vec3::new(2.1, 2.1, 2.1), Vec3::new(3.4, 3.4, 3.4)];
        let passes = frame_passes(Some(bases), bases, 5, Some(hole));
        assert_eq!(passes.len(), 3);
        let dirty = passes[0];
        assert_eq!((dirty.count, dirty.fresh, dirty.spread), (1, 0, 0));
        assert_eq!(dirty.parts[0].min, [3; 3]);
        assert_eq!(dirty.parts[0].size, [5; 3]);
        assert_eq!(dirty.parts[0].stride, 1);

        let outside = [Vec3::new(-90.0, 0.0, 0.0), Vec3::new(-80.0, 1.0, 1.0)];
        assert_eq!(dirty_cells(bases[0], outside), None);
        let everything = [Vec3::new(0.0, 0.0, 0.0), Vec3::new(30.0, 15.0, 30.0)];
        assert_eq!(dirty_cells(bases[0], everything), None);
    }

    /// The parameter block is laid out as the shader reads it.
    #[test]
    fn pass_block_matches_the_shader() {
        assert_eq!(size_of::<Part>(), 48);
        assert_eq!(size_of::<PassParams>(), 160);
        assert!(size_of::<PassParams>() as u64 <= PARAMS_STRIDE);
    }
}
