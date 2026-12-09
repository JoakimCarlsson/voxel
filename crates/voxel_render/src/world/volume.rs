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
//!
//! However many boxes a frame patches, it records a handful of dispatches:
//! one that clears, one that gathers, up to three that splat and one per
//! occupancy level. Each works through a list of boxes or of grids, so a
//! frame in which a thousand fragments fly costs their cells and not a
//! dispatch for each.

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

/// Bytes between the parameter blocks of two dispatches, the largest uniform
/// offset alignment a device may ask for.
const PARAMS_STRIDE: u64 = 256;

/// Dispatches one frame records at most; one that would be past them is left
/// out, which takes more grids than the voxel buffer holds.
const MAX_DISPATCHES: usize = 64;

/// Words a box takes in the pass list, as `BOX_WORDS` in the shader: its
/// first cell, a value, its size, a count, its workgroups along each axis and
/// the workgroups of the boxes before it in its dispatch.
const BOX_WORDS: usize = 12;

/// Workgroups across a dispatch over boxes at most; a dispatch of more has
/// rows of this many.
const DISPATCH_WIDTH: u32 = 16384;

/// Grids one splat dispatch takes at most, under the most workgroups a
/// device takes along one axis.
const SPLAT_GRIDS: usize = 32768;

/// How many workgroups of 256 threads splat one grid, by the most voxels a
/// grid of the tier has: a fragment of a few voxels starts one workgroup and
/// not the sixty-four a building needs.
const SPLAT_TIERS: [(u64, u32); 3] = [(16_384, 1), (262_144, 8), (u64::MAX, 64)];

/// Cells a volume too large for the device loses from its top at a time.
const HEIGHT_STEP: u32 = 32;

/// The block one dispatch reads, as `VolumePass` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
struct PassParams {
    /// The word of the pass list its boxes or grids start at.
    first: u32,
    /// How many boxes or grids it works through.
    count: u32,
    /// The workgroups across a dispatch over boxes.
    width: u32,
    /// The level to downsample into, or the workgroups that splat one grid.
    value: u32,
}

/// What one recorded dispatch does.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// Zeroes the whole volume.
    Clear,
    /// Gathers boxes of ids from their candidate grids, with its parameter
    /// slot and its workgroups; a box of no candidates is cleared.
    Gather(u32, u32),
    /// Splats a list of grids, with its parameter slot, the number of grids
    /// and the workgroups each takes.
    Splat(u32, u32, u32),
    /// Downsamples boxes into a level, with its parameter slot and its
    /// workgroups.
    Downsample(u32, u32),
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

/// A box a dispatch fills, with what it reads beside its cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoxWork {
    /// The cells.
    cells: CellBox,
    /// Where the candidates of a gather start in the pass list.
    value: u32,
    /// How many candidates a gather has.
    count: u32,
}

impl BoxWork {
    /// A box that is cleared, or downsampled.
    fn plain(cells: CellBox) -> Self {
        Self {
            cells,
            value: 0,
            count: 0,
        }
    }
}

/// What a frame's dispatches read, as it is being planned: the pass list and
/// the parameter block of each dispatch.
#[derive(Default)]
struct Plan {
    /// The pass list: runs of candidate grids, lists of grids to splat and
    /// tables of boxes.
    list: Vec<u32>,
    /// The parameter block of each dispatch.
    blocks: Vec<PassParams>,
    /// The dispatches.
    steps: Vec<Step>,
}

impl Plan {
    /// Appends the table of `boxes` to the pass list and returns the block of
    /// a dispatch over them with its workgroups, or nothing for no boxes. A
    /// box without cells is left out.
    fn boxes(&mut self, boxes: &[BoxWork], value: u32) -> Option<(u32, u32)> {
        let first = self.list.len() as u32;
        let mut count = 0_u32;
        let mut groups = 0_u32;
        for work in boxes.iter().filter(|work| !work.cells.is_empty()) {
            let size = work.cells.size();
            let along = size.map(|cells| cells.div_ceil(GROUP_SIDE));
            let low = work.cells.min.map(|cell| cell as u32);
            let words: [u32; BOX_WORDS] = [
                low[0], low[1], low[2], work.value, size[0], size[1], size[2], work.count,
                along[0], along[1], along[2], groups,
            ];
            self.list.extend(words);
            groups = groups.saturating_add(along[0] * along[1] * along[2]);
            count += 1;
        }
        if count == 0 || self.blocks.len() >= MAX_DISPATCHES {
            return None;
        }
        self.blocks.push(PassParams {
            first,
            count,
            width: groups.min(DISPATCH_WIDTH),
            value,
        });
        Some((self.blocks.len() as u32 - 1, groups))
    }

    /// Adds a dispatch that gathers `boxes`, or clears those of no candidates.
    fn gather(&mut self, boxes: &[BoxWork]) {
        if let Some((slot, groups)) = self.boxes(boxes, 0) {
            self.steps.push(Step::Gather(slot, groups));
        }
    }

    /// Adds the dispatches that splat `grids`, grid table indices in rising
    /// order: one for each tier of [`SPLAT_TIERS`] that has grids, by the
    /// voxels `records` give each.
    fn splat(&mut self, grids: &[u32], records: &[GridRecord]) {
        let voxels = |grid: u32| {
            records.get(grid as usize).map_or(0, |record| {
                record
                    .dims
                    .iter()
                    .map(|&side| u64::from(side))
                    .product::<u64>()
            })
        };
        let mut least = 0_u64;
        for (most, slices) in SPLAT_TIERS {
            let tier: Vec<u32> = grids
                .iter()
                .copied()
                .filter(|&grid| {
                    let size = voxels(grid);
                    size >= least && (size < most || most == u64::MAX)
                })
                .collect();
            least = most;
            for run in tier.chunks(SPLAT_GRIDS) {
                if self.blocks.len() >= MAX_DISPATCHES {
                    return;
                }
                self.blocks.push(PassParams {
                    first: self.list.len() as u32,
                    count: run.len() as u32,
                    width: 0,
                    value: slices,
                });
                self.list.extend_from_slice(run);
                self.steps.push(Step::Splat(
                    self.blocks.len() as u32 - 1,
                    run.len() as u32,
                    slices,
                ));
            }
        }
    }

    /// Adds the dispatches that rebuild every occupancy level over `boxes` of
    /// the ids, one for each level.
    fn downsample(&mut self, boxes: Vec<CellBox>) {
        let mut level_boxes = boxes;
        for level in 0..OCCUPANCY_LEVELS {
            level_boxes = level_boxes.iter().map(CellBox::coarser).collect();
            let work: Vec<BoxWork> = level_boxes.iter().copied().map(BoxWork::plain).collect();
            if let Some((slot, groups)) = self.boxes(&work, level as u32) {
                self.steps.push(Step::Downsample(slot, groups));
            }
        }
    }
}

/// The cells, passes and bookkeeping of the world volume.
pub struct Cells {
    /// The ids and occupancy levels.
    cells: GrowBuffer,
    /// The dimensions the cells were sized for.
    dims: [u32; 3],
    /// Compares each frame's grids with the last frame's.
    tracker: Tracker,
    /// Gathers the ids of boxes.
    gather: wgpu::ComputePipeline,
    /// Splats a list of grids.
    splat: wgpu::ComputePipeline,
    /// Reduces boxes of a level into the next.
    downsample: wgpu::ComputePipeline,
    /// The layout of the pass group.
    layout: wgpu::BindGroupLayout,
    /// The dispatch parameters, one block every [`PARAMS_STRIDE`] bytes.
    params: wgpu::Buffer,
    /// The pass list: the grids each gather considers, the grids each splat
    /// writes and the boxes each dispatch fills.
    list: GrowBuffer,
    /// The group over the parameters and the pass list.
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
            size: PARAMS_STRIDE * MAX_DISPATCHES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let list = GrowBuffer::new(device, "world volume pass list");
        let group = Self::bind(device, &pass_layout, &params, &list);
        Self {
            cells: GrowBuffer::new(device, "world volume cells"),
            dims: [0; 3],
            tracker: Tracker::default(),
            gather: pipeline("gather"),
            splat: pipeline("splat"),
            downsample: pipeline("downsample"),
            layout: pass_layout,
            params,
            list,
            group,
            steps: Vec::new(),
            changed: None,
        }
    }

    /// Creates the group over the parameter blocks and the pass list.
    fn bind(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        params: &wgpu::Buffer,
        list: &GrowBuffer,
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
                    resource: list.buffer().as_entire_binding(),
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

    /// The volume a frame asks for, lowered until it fits the largest
    /// storage buffer of the device: a volume too large keeps its ground and
    /// loses height from the top, [`HEIGHT_STEP`] cells at a time, instead of
    /// not being used at all, which would send every ray through the cell
    /// index. What lies above it is traced through the index, as anything
    /// outside a volume is.
    pub fn fitted(gpu: &Gpu, placement: &Placement) -> Placement {
        let mut fitted = *placement;
        while fitted.dims.y > HEIGHT_STEP
            && !Self::fits(gpu, [fitted.dims.x, fitted.dims.y, fitted.dims.z])
        {
            fitted.dims.y -= HEIGHT_STEP;
        }
        fitted
    }

    /// Whether the volume holds the grid at `place` of the grid table of the
    /// frame last prepared, where the grid lies inside it. A small grid in
    /// motion is kept out of the volume and belongs in the cell index.
    pub fn holds(&self, place: usize) -> bool {
        self.tracker.holds(place)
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
        let plan = plan(&update, dims, records);
        if !plan.list.is_empty() && self.list.write(gpu, bytemuck::cast_slice(&plan.list)) {
            self.group = Self::bind(&gpu.device, &self.layout, &self.params, &self.list);
        }
        for (slot, block) in plan.blocks.iter().enumerate() {
            gpu.queue.write_buffer(
                &self.params,
                slot as u64 * PARAMS_STRIDE,
                bytemuck::bytes_of(block),
            );
        }
        self.steps = plan.steps;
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
                Step::Gather(slot, groups) => (&self.gather, slot, box_dispatch(groups)),
                Step::Splat(slot, grids, slices) => (&self.splat, slot, [grids, slices, 1]),
                Step::Downsample(slot, groups) => (&self.downsample, slot, box_dispatch(groups)),
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &self.group, &[slot * PARAMS_STRIDE as u32]);
            pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
        }
    }
}

/// The dispatches `update` asks for in a volume of `dims` cells over the grids
/// of `records`, with the pass list and the parameter blocks they read.
///
/// A patch clears the regions that are splatted in one dispatch and gathers
/// the others in the next, so a cell two regions share ends as the gather
/// left it or higher; it then splats the grids of the cleared regions, each
/// once however many regions name it, and downsamples every region.
fn plan(update: &Update, dims: [u32; 3], records: &[GridRecord]) -> Plan {
    let mut plan = Plan::default();
    match update {
        Update::Idle => {}
        Update::Rebuild => {
            plan.steps.push(Step::Clear);
            let every: Vec<u32> = (0..records.len() as u32).collect();
            plan.splat(&every, records);
            let whole = CellBox {
                min: [0; 3],
                max: dims.map(|axis| axis as i32),
            };
            plan.downsample(vec![whole]);
        }
        Update::Patch {
            regions,
            candidates,
        } => {
            plan.list.extend_from_slice(candidates);
            let cleared: Vec<BoxWork> = regions
                .iter()
                .filter(|region| region.splat)
                .map(|region| BoxWork::plain(region.cells))
                .collect();
            let gathered: Vec<BoxWork> = regions
                .iter()
                .filter(|region| !region.splat)
                .map(|region| BoxWork {
                    cells: region.cells,
                    value: region.candidate_offset,
                    count: region.candidate_count,
                })
                .collect();
            plan.gather(&cleared);
            plan.gather(&gathered);
            let mut splatted: Vec<u32> = regions
                .iter()
                .filter(|region| region.splat)
                .flat_map(|region| {
                    let first = region.candidate_offset as usize;
                    candidates[first..first + region.candidate_count as usize]
                        .iter()
                        .copied()
                })
                .collect();
            splatted.sort_unstable();
            splatted.dedup();
            plan.splat(&splatted, records);
            plan.downsample(regions.iter().map(|region| region.cells).collect());
        }
    }
    plan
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

/// The workgroups along each axis of a dispatch over boxes that take `groups`
/// workgroups between them: rows of [`DISPATCH_WIDTH`], the last one partly
/// past the boxes.
fn box_dispatch(groups: u32) -> [u32; 3] {
    let width = groups.clamp(1, DISPATCH_WIDTH);
    [width, groups.div_ceil(width), 1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use regions::Region;

    /// The record of a grid of `side` voxels a side.
    fn record(side: u32) -> GridRecord {
        GridRecord {
            origin: [0.0; 3],
            voxel_word_offset: 0,
            dims: [side; 3],
            palette_offset: 0,
            basis_x: [1.0, 0.0, 0.0],
            inverse_x: 1.0,
            basis_y: [0.0, 1.0, 0.0],
            inverse_y: 1.0,
            basis_z: [0.0, 0.0, 1.0],
            inverse_z: 1.0,
            dissolve: 0,
            padding: [0; 3],
        }
    }

    /// A region of `side` cells a side at `min` on every axis.
    fn region(min: i32, side: i32, candidates: (u32, u32), splat: bool) -> Region {
        Region {
            cells: CellBox {
                min: [min; 3],
                max: [min + side; 3],
            },
            candidate_offset: candidates.0,
            candidate_count: candidates.1,
            splat,
        }
    }

    #[test]
    fn a_patch_of_many_regions_takes_a_dispatch_per_kind_and_level() {
        let records = [record(4), record(8), record(100)];
        let update = Update::Patch {
            regions: vec![
                region(0, 9, (0, 1), false),
                region(40, 30, (1, 2), true),
                region(100, 5, (3, 1), false),
                region(200, 12, (4, 3), true),
            ],
            candidates: vec![0, 1, 2, 0, 0, 1, 2],
        };
        let plan = plan(&update, [256; 3], &records);
        let kinds: Vec<&str> = plan
            .steps
            .iter()
            .map(|step| match step {
                Step::Clear => "clear",
                Step::Gather(..) => "gather",
                Step::Splat(..) => "splat",
                Step::Downsample(..) => "downsample",
            })
            .collect();
        let mut expected = vec!["gather", "gather", "splat", "splat"];
        expected.extend(["downsample"; OCCUPANCY_LEVELS]);
        assert_eq!(kinds, expected);
        let Step::Splat(small, 2, 1) = plan.steps[2] else {
            panic!(
                "expected the two small grids first, got {:?}",
                plan.steps[2]
            );
        };
        let small = plan.blocks[small as usize];
        assert_eq!(&plan.list[small.first as usize..][..2], &[0, 1]);
        assert!(matches!(plan.steps[3], Step::Splat(_, 1, 64)));
    }

    #[test]
    fn a_box_table_counts_the_workgroups_before_each_box() {
        let mut plan = Plan::default();
        let boxes = [
            BoxWork::plain(CellBox {
                min: [-3, 0, 2],
                max: [6, 4, 3],
            }),
            BoxWork::plain(CellBox::default()),
            BoxWork {
                cells: CellBox {
                    min: [8; 3],
                    max: [16; 3],
                },
                value: 7,
                count: 2,
            },
        ];
        let Some((slot, groups)) = plan.boxes(&boxes, 5) else {
            panic!("two boxes have cells");
        };
        assert_eq!(groups, 3 + 8);
        assert_eq!(
            plan.blocks[slot as usize],
            PassParams {
                first: 0,
                count: 2,
                width: 11,
                value: 5
            }
        );
        assert_eq!(plan.list.len(), 2 * BOX_WORDS);
        assert_eq!(
            &plan.list[..BOX_WORDS],
            &[-3_i32 as u32, 0, 2, 0, 9, 4, 1, 0, 3, 1, 1, 0]
        );
        assert_eq!(
            &plan.list[BOX_WORDS..],
            &[8, 8, 8, 7, 8, 8, 8, 2, 2, 2, 2, 3]
        );
    }

    #[test]
    fn a_rebuild_splats_every_grid_once_and_downsamples_the_whole_volume() {
        let records = [record(4), record(100), record(30)];
        let plan = plan(&Update::Rebuild, [64, 32, 64], &records);
        assert!(matches!(plan.steps[0], Step::Clear));
        let mut splatted: Vec<u32> = plan
            .steps
            .iter()
            .filter_map(|step| match *step {
                Step::Splat(slot, count, _) => {
                    let first = plan.blocks[slot as usize].first as usize;
                    Some(plan.list[first..first + count as usize].to_vec())
                }
                _ => None,
            })
            .flatten()
            .collect();
        splatted.sort_unstable();
        assert_eq!(splatted, vec![0, 1, 2]);
        let levels = plan
            .steps
            .iter()
            .filter(|step| matches!(step, Step::Downsample(..)))
            .count();
        assert_eq!(levels, OCCUPANCY_LEVELS);
        assert_eq!(box_dispatch(40_000), [DISPATCH_WIDTH, 3, 1]);
    }
}
