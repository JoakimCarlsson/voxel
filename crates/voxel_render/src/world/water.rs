//! The water pass: every water patch is drawn as a height field behind the
//! depth of the G-buffer, into two images that say where the surface is and
//! how the water moves. The composite shades water from them.
//!
//! A patch keeps a buffer of its columns, written only when its version
//! changes, and a small block of its placement. Where a patch with smaller
//! cells covers part of a coarser one, the coarser one is not drawn there.

use std::collections::HashMap;

use crate::device::Gpu;
use crate::frame::{RenderFrame, WaterCell, WaterPatch};
use crate::world::layout::{layout, storage_buffer, uniform_buffer};

/// The format of the two images the pass writes.
const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Seconds after which the ripple clock starts over.
const CLOCK_PERIOD: f32 = 3600.0;

/// Cells a coarser patch keeps drawing inside the edge of a finer one, so no
/// gap opens between the two.
const HOLE_INSET_CELLS: f32 = 1.5;

/// The block a patch's draw reads.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct WaterParams {
    /// World X and Z of the centre of the first cell.
    origin: [f32; 2],
    /// Side of a cell.
    cell: f32,
    /// Seconds the ripples have run.
    clock: f32,
    /// Cells along X and Z.
    dims: [u32; 2],
    /// Padding.
    padding: [u32; 2],
    /// Least X and Z of the rectangle a finer patch covers.
    hole_min: [f32; 2],
    /// Greatest X and Z of that rectangle; below the least for none.
    hole_max: [f32; 2],
}

const _: () = assert!(size_of::<WaterParams>() == 48);

/// What the pass keeps of one patch.
struct PatchBuffers {
    /// The columns.
    cells: wgpu::Buffer,
    /// How many columns the buffer has room for.
    capacity: u64,
    /// The patch's block.
    params: wgpu::Buffer,
    /// The group over both.
    group: wgpu::BindGroup,
    /// The version the columns were written from.
    version: u64,
    /// Vertices of the patch's quads.
    vertices: u32,
}

/// The pipeline and buffers that draw water surfaces.
pub struct WaterPass {
    /// Draws a patch.
    pipeline: wgpu::RenderPipeline,
    /// The layout of a patch's group.
    layout: wgpu::BindGroupLayout,
    /// The buffers by patch key.
    patches: HashMap<u32, PatchBuffers>,
    /// The keys to draw this frame, coarsest first.
    draws: Vec<u32>,
    /// Seconds the ripples have run.
    clock: f32,
}

/// The least and greatest X and Z a patch covers.
fn bounds(patch: &WaterPatch<'_>) -> ([f32; 2], [f32; 2]) {
    let span = |cells: u32| cells.saturating_sub(1) as f32 * patch.cell;
    (
        patch.origin,
        [
            patch.origin[0] + span(patch.dims[0]),
            patch.origin[1] + span(patch.dims[1]),
        ],
    )
}

/// The rectangle of a patch that a finer patch of the frame covers, drawn in
/// by a margin, or an empty one.
fn hole(patch: &WaterPatch<'_>, patches: &[WaterPatch<'_>]) -> ([f32; 2], [f32; 2]) {
    let finer = patches
        .iter()
        .filter(|other| other.cell < patch.cell && other.cells.len() >= 4)
        .min_by(|a, b| a.cell.total_cmp(&b.cell));
    let Some(finer) = finer else {
        return ([1.0, 1.0], [0.0, 0.0]);
    };
    let (low, high) = bounds(finer);
    let inset = finer.cell * HOLE_INSET_CELLS;
    (
        [low[0] + inset, low[1] + inset],
        [high[0] - inset, high[1] - inset],
    )
}

impl WaterPass {
    /// Builds the pipeline over the frame's group layout.
    pub fn new(gpu: &Gpu, frame_layout: &wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let group_layout = layout(
            device,
            "water",
            &[
                uniform_buffer(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                storage_buffer(1, wgpu::ShaderStages::VERTEX, true),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water"),
            bind_group_layouts: &[Some(frame_layout), Some(&group_layout)],
            immediate_size: 0,
        });
        let shader = crate::world::shader::module(
            device,
            "water",
            &[
                crate::world::shader::FRAME,
                include_str!("../shaders/water.wgsl"),
            ],
        );
        let target = Some(wgpu::ColorTargetState {
            format: IMAGE_FORMAT,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[target.clone(), target],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            layout: group_layout,
            patches: HashMap::new(),
            draws: Vec::new(),
            clock: 0.0,
        }
    }

    /// Creates the buffers of a patch with room for `capacity` columns.
    fn allocate(&self, gpu: &Gpu, capacity: u64) -> PatchBuffers {
        let cells = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water cells"),
            size: capacity.max(1) * size_of::<WaterCell>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let params = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water params"),
            size: size_of::<WaterParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: cells.as_entire_binding(),
                },
            ],
        });
        PatchBuffers {
            cells,
            capacity,
            params,
            group,
            version: 0,
            vertices: 0,
        }
    }

    /// Takes the water of a frame: writes the patches that changed, drops the
    /// buffers of those that are gone and chooses what to draw.
    pub fn prepare(&mut self, gpu: &Gpu, frame: &RenderFrame<'_>) {
        self.clock = (self.clock + frame.delta_seconds.max(0.0)) % CLOCK_PERIOD;
        self.draws.clear();
        let live: Vec<u32> = frame.water.iter().map(|patch| patch.key).collect();
        self.patches.retain(|key, _| live.contains(key));
        if !frame.water_settings.enabled {
            return;
        }
        let mut order: Vec<&WaterPatch<'_>> = frame
            .water
            .iter()
            .filter(|patch| {
                patch.dims[0] >= 2
                    && patch.dims[1] >= 2
                    && patch.cells.len() == patch.dims[0] as usize * patch.dims[1] as usize
            })
            .collect();
        order.sort_by(|a, b| b.cell.total_cmp(&a.cell).then(a.key.cmp(&b.key)));
        for patch in order {
            let count = patch.cells.len() as u64;
            let fits = self
                .patches
                .get(&patch.key)
                .is_some_and(|buffers| buffers.capacity >= count);
            if !fits {
                let buffers = self.allocate(gpu, count.next_power_of_two());
                self.patches.insert(patch.key, buffers);
            }
            let Some(buffers) = self.patches.get_mut(&patch.key) else {
                continue;
            };
            if buffers.version != patch.version {
                let words: Vec<[f32; 4]> = patch
                    .cells
                    .iter()
                    .map(|cell| [cell.surface, cell.depth, cell.velocity_x, cell.velocity_z])
                    .collect();
                gpu.queue
                    .write_buffer(&buffers.cells, 0, bytemuck::cast_slice(&words));
                buffers.version = patch.version;
            }
            let (hole_min, hole_max) = hole(patch, &frame.water);
            let params = WaterParams {
                origin: patch.origin,
                cell: patch.cell,
                clock: self.clock,
                dims: patch.dims,
                padding: [0; 2],
                hole_min,
                hole_max,
            };
            gpu.queue
                .write_buffer(&buffers.params, 0, bytemuck::bytes_of(&params));
            buffers.vertices = (patch.dims[0] - 1) * (patch.dims[1] - 1) * 6;
            self.draws.push(patch.key);
        }
    }

    /// Draws the frame's patches into the two water images, which are
    /// cleared first, behind the depth of the G-buffer.
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::BindGroup,
        images: [&wgpu::TextureView; 2],
        depth: &wgpu::TextureView,
    ) {
        let attachment = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("water"),
            color_attachments: &[attachment(images[0]), attachment(images[1])],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        if self.draws.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, frame, &[]);
        for key in &self.draws {
            let Some(buffers) = self.patches.get(key) else {
                continue;
            };
            pass.set_bind_group(1, &buffers.group, &[]);
            pass.draw(0..buffers.vertices, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A patch of `dims` cells of `cell` metres at the origin, with `cells`.
    fn patch(key: u32, cell: f32, dims: u32, cells: &[WaterCell]) -> WaterPatch<'_> {
        WaterPatch {
            key,
            version: 1,
            origin: [0.0, 0.0],
            cell,
            dims: [dims, dims],
            cells,
        }
    }

    #[test]
    fn a_coarse_patch_is_cut_where_a_finer_one_lies() {
        let coarse_cells = vec![WaterCell::default(); 16];
        let fine_cells = vec![WaterCell::default(); 121];
        let patches = [
            patch(1, 8.0, 4, &coarse_cells),
            patch(2, 1.0, 11, &fine_cells),
        ];
        let (low, high) = hole(&patches[0], &patches);
        assert_eq!(low, [1.5, 1.5]);
        assert_eq!(high, [8.5, 8.5]);
        let (low, high) = hole(&patches[1], &patches);
        assert!(low[0] > high[0]);
    }
}
