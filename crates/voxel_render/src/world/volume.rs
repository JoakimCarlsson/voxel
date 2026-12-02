//! The world volume: one grid id per voxel sized cell over a box of the world,
//! and six occupancy levels over it, each a 2x2x2 reduction of the one below.
//! Shadow, occlusion and reflection rays walk it and skip empty space two to
//! sixty-four cells at a time, then test only the grids the cells name.
//!
//! The cells live in one storage buffer: the ids, then the occupancy levels.
//! Compute passes fill it. A frame in which no grid changed touches nothing; a
//! grid that changed marks the cells it covered and covers, and only those are
//! gathered again and downsampled; the first frame, a changed volume and a
//! changed list of grids rebuild all of it.

mod regions;

use bytemuck::{Pod, Zeroable};
use voxel_math::Vec3;

use crate::device::Gpu;
use crate::frame::{VOXEL_SIZE_METERS, WorldVolume as Placement};
use crate::grid_table::GridRecord;
use crate::world::grow_buffer::{self, GrowBuffer};
use crate::world::layout::{layout, storage_buffer, uniform_buffer};
use crate::world::shader::{FRAME, WORLD_VOLUME, module};

pub use regions::{GridKey, Tracker, Update, grid_fits};

use regions::CellBox;

/// Occupancy levels over the ids.
pub const OCCUPANCY_LEVELS: usize = 6;

/// Occupancy levels whose offsets the frame uniforms carry; the shaders work
/// out the offsets of the levels above from the extents.
pub const UNIFORM_LEVELS: usize = 4;

/// Threads along one side of a volume workgroup.
const GROUP_SIDE: u32 = 4;

/// Workgroups that splat one grid, as `SPLAT_SLICES` in the shader.
const SPLAT_SLICES: u32 = 64;

/// Bytes between the parameter blocks of two dispatches, the largest uniform
/// offset alignment a device may ask for.
const PARAMS_STRIDE: u64 = 256;

/// Dispatches one frame records at most: a gather and a splat per region and
/// a downsample of every level per region, or a build and one downsample per
/// level.
const MAX_DISPATCHES: u64 = 1 + regions::MAX_REGIONS as u64 * (2 + OCCUPANCY_LEVELS as u64);

/// The block one dispatch reads, as `VolumePass` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
struct PassParams {
    /// The first cell of the box.
    min: [i32; 3],
    /// The level to downsample into, or the offset of the gather's candidates.
    value: u32,
    /// The size of the box in cells.
    size: [u32; 3],
    /// The number of candidates of a gather.
    count: u32,
}

/// What one recorded dispatch does.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// Zeroes the whole volume.
    Clear,
    /// Splats every grid into the ids, one workgroup per grid; holds the grid count.
    Build(u32),
    /// Gathers a box of ids from candidate grids, with its parameter slot; a
    /// gather of no candidates clears the box.
    Gather(u32, [u32; 3]),
    /// Splats the candidate grids of a cleared region, with its parameter
    /// slot and the number of candidates.
    Splat(u32, u32),
    /// Downsamples a box into a level, with its parameter slot.
    Downsample(u32, [u32; 3]),
}

/// The cells of a level of the volume, rounding up.
pub fn level_extent(dims: [u32; 3], level: usize) -> [u32; 3] {
    dims.map(|cells| cells.div_ceil(2 << level).max(1))
}

/// The words of the ids and of each occupancy level of a volume of `dims` cells.
fn level_words(dims: [u32; 3]) -> [u64; OCCUPANCY_LEVELS + 1] {
    let cells = |extent: [u32; 3]| extent.iter().map(|&axis| u64::from(axis)).product::<u64>();
    let mut words = [cells(dims); OCCUPANCY_LEVELS + 1];
    for level in 0..OCCUPANCY_LEVELS {
        words[level + 1] = cells(level_extent(dims, level));
    }
    words
}

/// The word offset of each of the first [`UNIFORM_LEVELS`] occupancy levels
/// in the buffer, the ids being first.
pub fn occupancy_offsets(dims: [u32; 3]) -> [u32; UNIFORM_LEVELS] {
    let words = level_words(dims);
    let mut offsets = [0; UNIFORM_LEVELS];
    let mut next = words[0];
    for level in 0..UNIFORM_LEVELS {
        offsets[level] = next as u32;
        next += words[level + 1];
    }
    offsets
}

/// The words a volume of `dims` cells takes.
pub fn total_words(dims: [u32; 3]) -> u64 {
    level_words(dims).iter().sum()
}

/// The cells, passes and bookkeeping of the world volume.
pub struct Cells {
    /// The ids and occupancy levels.
    cells: GrowBuffer,
    /// The dimensions the cells were sized for.
    dims: [u32; 3],
    /// Compares each frame's grids with the last frame's.
    tracker: Tracker,
    /// Splats every grid.
    build: wgpu::ComputePipeline,
    /// Gathers the ids of a box.
    gather: wgpu::ComputePipeline,
    /// Splats the candidate grids of a region.
    splat: wgpu::ComputePipeline,
    /// Reduces a box of a level into the next.
    downsample: wgpu::ComputePipeline,
    /// The layout of the pass group.
    layout: wgpu::BindGroupLayout,
    /// The dispatch parameters, one block every [`PARAMS_STRIDE`] bytes.
    params: wgpu::Buffer,
    /// The grids each gather considers.
    candidates: GrowBuffer,
    /// The group over the parameters and candidates.
    group: wgpu::BindGroup,
    /// The dispatches the frame being recorded runs.
    steps: Vec<Step>,
    /// The world bounds of the cells this frame patches, lowest corner then
    /// highest; none when nothing changed or all of the volume is rebuilt.
    changed: Option<[Vec3; 2]>,
}

impl Cells {
    /// Builds the passes over the frame group's layout.
    pub fn new(gpu: &Gpu, frame_layout: &wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let compute = wgpu::ShaderStages::COMPUTE;
        let pass_layout = layout(
            device,
            "world volume",
            &[
                wgpu::BindGroupLayoutEntry {
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(size_of::<PassParams>() as u64),
                    },
                    ..uniform_buffer(0, compute)
                },
                storage_buffer(1, compute, true),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("world volume"),
            bind_group_layouts: &[Some(frame_layout), Some(&pass_layout)],
            immediate_size: 0,
        });
        let shader = module(device, "world volume", &[FRAME, WORLD_VOLUME]);
        let pipeline = |entry: &'static str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("world volume params"),
            size: PARAMS_STRIDE * MAX_DISPATCHES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let candidates = GrowBuffer::new(device, "world volume candidates");
        let group = Self::bind(device, &pass_layout, &params, &candidates);
        Self {
            cells: GrowBuffer::new(device, "world volume cells"),
            dims: [0; 3],
            tracker: Tracker::default(),
            build: pipeline("build"),
            gather: pipeline("gather"),
            splat: pipeline("splat"),
            downsample: pipeline("downsample"),
            layout: pass_layout,
            params,
            candidates,
            group,
            steps: Vec::new(),
            changed: None,
        }
    }

    /// Creates the group over the parameter blocks and the candidates.
    fn bind(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        params: &wgpu::Buffer,
        candidates: &GrowBuffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world volume"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: params,
                        offset: 0,
                        size: wgpu::BufferSize::new(size_of::<PassParams>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: candidates.buffer().as_entire_binding(),
                },
            ],
        })
    }

    /// The buffer the frame group binds.
    pub fn buffer(&self) -> &wgpu::Buffer {
        self.cells.buffer()
    }

    /// Whether a volume of `dims` cells fits the largest storage buffer of
    /// the device.
    pub fn fits(gpu: &Gpu, dims: [u32; 3]) -> bool {
        dims.iter().all(|&axis| axis > 0)
            && total_words(dims) * 4 <= grow_buffer::device_limit(&gpu.device)
    }

    /// Plans the frame's work for a volume of `placement`, which `fits`, over
    /// `grids` and their `records`, and writes what the passes read. Returns
    /// whether the cell buffer was replaced, so the frame group must be bound
    /// again.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        placement: &Placement,
        grids: &[GridKey<'_>],
        records: &[GridRecord],
    ) -> bool {
        let dims = [placement.dims.x, placement.dims.y, placement.dims.z];
        let replaced = self.cells.reserve(gpu, total_words(dims) * 4);
        if replaced {
            self.tracker.reset();
        }
        let update = self.tracker.update(placement, grids, records);
        self.dims = dims;
        self.changed = patched_bounds(&update, placement);
        self.steps = self.plan(gpu, &update, grids.len() as u32);
        replaced
    }

    /// The world bounds of the cells the frame being recorded patches, lowest
    /// corner then highest; none when nothing changed or all of the volume is
    /// rebuilt.
    pub fn changed(&self) -> Option<[Vec3; 2]> {
        self.changed
    }

    /// Stops using the volume, so the next volume rebuilds.
    pub fn release(&mut self) {
        self.tracker.reset();
        self.steps.clear();
        self.changed = None;
        self.dims = [0; 3];
    }

    /// The dispatches `update` asks for, with their parameters and candidates written.
    fn plan(&mut self, gpu: &Gpu, update: &Update, grid_count: u32) -> Vec<Step> {
        let mut blocks: Vec<PassParams> = Vec::new();
        let mut steps = Vec::new();
        match update {
            Update::Idle => {}
            Update::Rebuild => {
                steps.push(Step::Clear);
                if grid_count > 0 {
                    steps.push(Step::Build(grid_count));
                }
                let whole = CellBox {
                    min: [0; 3],
                    max: self.dims.map(|axis| axis as i32),
                };
                steps.extend(downsample_steps(vec![whole], &mut blocks));
            }
            Update::Patch {
                regions,
                candidates,
            } => {
                if self.candidates.write(gpu, bytemuck::cast_slice(candidates)) {
                    self.group =
                        Self::bind(&gpu.device, &self.layout, &self.params, &self.candidates);
                }
                let mut splats = Vec::new();
                for region in regions {
                    steps.push(Step::Gather(blocks.len() as u32, region.cells.size()));
                    blocks.push(PassParams {
                        min: region.cells.min,
                        value: region.candidate_offset,
                        size: region.cells.size(),
                        count: if region.splat {
                            0
                        } else {
                            region.candidate_count
                        },
                    });
                    if region.splat && region.candidate_count > 0 {
                        splats.push(Step::Splat(blocks.len() as u32, region.candidate_count));
                        blocks.push(PassParams {
                            min: region.cells.min,
                            value: region.candidate_offset,
                            size: region.cells.size(),
                            count: region.candidate_count,
                        });
                    }
                }
                steps.extend(splats);
                let boxes = regions.iter().map(|region| region.cells).collect();
                steps.extend(downsample_steps(boxes, &mut blocks));
            }
        }
        for (slot, block) in blocks.iter().enumerate() {
            gpu.queue.write_buffer(
                &self.params,
                slot as u64 * PARAMS_STRIDE,
                bytemuck::bytes_of(block),
            );
        }
        steps
    }

    /// Records the frame's work: a clear when the volume is rebuilt, then one
    /// compute pass, whose dispatches are ordered so each reads what the one
    /// before wrote.
    pub fn record(&self, encoder: &mut wgpu::CommandEncoder, frame: &wgpu::BindGroup) {
        if self.steps.is_empty() {
            return;
        }
        if self.steps.iter().any(|step| matches!(step, Step::Clear)) {
            encoder.clear_buffer(self.cells.buffer(), 0, None);
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("world volume"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, frame, &[]);
        for step in &self.steps {
            let (pipeline, slot, groups) = match *step {
                Step::Clear => continue,
                Step::Build(grids) => (&self.build, 0, [grids, SPLAT_SLICES, 1]),
                Step::Gather(slot, size) => (&self.gather, slot, box_groups(size)),
                Step::Splat(slot, grids) => (&self.splat, slot, [grids, SPLAT_SLICES, 1]),
                Step::Downsample(slot, size) => (&self.downsample, slot, box_groups(size)),
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &self.group, &[slot * PARAMS_STRIDE as u32]);
            pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
        }
    }
}

/// The world bounds of the regions `update` patches in a volume at
/// `placement`, lowest corner then highest; none unless it is a patch.
fn patched_bounds(update: &Update, placement: &Placement) -> Option<[Vec3; 2]> {
    let Update::Patch { regions, .. } = update else {
        return None;
    };
    let first = regions.first()?.cells;
    let (mut min, mut max) = (first.min, first.max);
    for region in regions {
        for axis in 0..3 {
            min[axis] = min[axis].min(region.cells.min[axis]);
            max[axis] = max[axis].max(region.cells.max[axis]);
        }
    }
    let corner = |cell: [i32; 3]| {
        Vec3::new(
            placement.origin.x + cell[0] as f32 * VOXEL_SIZE_METERS,
            placement.origin.y + cell[1] as f32 * VOXEL_SIZE_METERS,
            placement.origin.z + cell[2] as f32 * VOXEL_SIZE_METERS,
        )
    };
    Some([corner(min), corner(max)])
}

/// The downsample dispatches that rebuild every occupancy level over `boxes` of
/// the ids, with their parameter blocks appended to `blocks`.
fn downsample_steps(boxes: Vec<CellBox>, blocks: &mut Vec<PassParams>) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut level_boxes = boxes;
    for level in 0..OCCUPANCY_LEVELS {
        level_boxes = level_boxes.iter().map(CellBox::coarser).collect();
        for cells in &level_boxes {
            steps.push(Step::Downsample(blocks.len() as u32, cells.size()));
            blocks.push(PassParams {
                min: cells.min,
                value: level as u32,
                size: cells.size(),
                count: 0,
            });
        }
    }
    steps
}

/// The workgroups that cover a box of `size` cells.
fn box_groups(size: [u32; 3]) -> [u32; 3] {
    size.map(|cells| cells.div_ceil(GROUP_SIDE))
}
