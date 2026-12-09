//! The pass that puts the packed voxels of an upload in the voxel buffer.

use wgpu::util::DeviceExt;

use crate::device::Gpu;
use crate::grid_table::Packed;
use crate::world::layout::{layout, storage_buffer};
use crate::world::shader::module;

/// The pass.
const SOURCE: &str = include_str!("../shaders/voxel_scatter.wgsl");

/// Threads of a workgroup of the pass, each of which copies one stretch.
const WORKGROUP: u32 = 64;

/// The packed voxels of an upload in buffers of their own, ready for the
/// pass.
pub struct Staged {
    /// The voxels, four to a word.
    words: wgpu::Buffer,
    /// Where each stretch of them goes.
    stretches: wgpu::Buffer,
    /// How many stretches there are.
    count: u32,
}

impl Staged {
    /// Copies packed voxels into buffers of their own, or gives nothing
    /// when none were packed. It reads nothing but the device, so the
    /// thread that packed them may make the buffers too.
    pub fn of(gpu: &Gpu, packed: &Packed) -> Option<Self> {
        if packed.stretches.is_empty() || packed.words.is_empty() {
            return None;
        }
        let buffer = |label: &str, contents: &[u8]| {
            gpu.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage: wgpu::BufferUsages::STORAGE,
                })
        };
        Some(Self {
            words: buffer("packed voxels", bytemuck::cast_slice(&packed.words)),
            stretches: buffer("packed stretches", bytemuck::cast_slice(&packed.stretches)),
            count: u32::try_from(packed.stretches.len()).ok()?,
        })
    }
}

/// The compute pass that copies packed stretches of voxels to where they go
/// in the voxel buffer.
pub struct Scatter {
    /// The pipeline.
    pipeline: wgpu::ComputePipeline,
    /// The layout of its group.
    layout: wgpu::BindGroupLayout,
}

impl Scatter {
    /// Builds the pass.
    pub fn new(device: &wgpu::Device) -> Self {
        let label = "voxel scatter";
        let compute = wgpu::ShaderStages::COMPUTE;
        let group_layout = layout(
            device,
            label,
            &[
                storage_buffer(0, compute, false),
                storage_buffer(1, compute, true),
                storage_buffer(2, compute, true),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(&group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            module: &module(device, label, &[SOURCE]),
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            pipeline,
            layout: group_layout,
        }
    }

    /// Puts staged voxels in place in `voxels`, the voxel buffer, and
    /// submits the pass, so that whatever is submitted next reads them.
    pub fn run(&self, gpu: &Gpu, voxels: &wgpu::Buffer, staged: &Staged) {
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("voxel scatter"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: voxels.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: staged.words.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: staged.stretches.as_entire_binding(),
                },
            ],
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("voxel scatter"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("voxel scatter"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(staged.count.div_ceil(WORKGROUP), 1, 1);
        }
        gpu.queue.submit([encoder.finish()]);
    }
}
