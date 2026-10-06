//! The pass that draws debug lines over the tone mapped image.

use crate::device::Gpu;
use crate::lines::{DebugLines, Segment};
use crate::world::grow_buffer::GrowBuffer;
use crate::world::layout::{layout, sampled_texture, storage_buffer, uniform_buffer};
use crate::world::shader::{FRAME, module};

/// Draws segments as screen space quads.
pub struct LinePass {
    /// The pipeline.
    pipeline: wgpu::RenderPipeline,
    /// The layout of group 1.
    layout: wgpu::BindGroupLayout,
    /// The segments of the frame.
    segments: GrowBuffer,
}

impl LinePass {
    /// Builds the pass for targets of `format` over the frame group's layout.
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    ) -> Self {
        let group_layout = layout(
            device,
            "debug lines",
            &[
                storage_buffer(0, wgpu::ShaderStages::VERTEX, true),
                sampled_texture(1, false),
                uniform_buffer(2, wgpu::ShaderStages::VERTEX_FRAGMENT),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("debug lines"),
            bind_group_layouts: &[Some(frame_layout), Some(&group_layout)],
            immediate_size: 0,
        });
        let module = module(
            device,
            "debug lines",
            &[FRAME, include_str!("../shaders/debug_lines.wgsl")],
        );
        let decode = if format.is_srgb() { 1.0 } else { 0.0 };
        let constants = [("DECODE_SRGB", decode)];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("debug lines"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &constants,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            layout: group_layout,
            segments: GrowBuffer::new(device, "debug segments"),
        }
    }

    /// Uploads `lines` and returns the group to draw them with, over the
    /// G-buffer position image and the present rectangle block.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        lines: &DebugLines,
        position: &wgpu::TextureView,
        present: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        self.segments
            .write(gpu, bytemuck::cast_slice::<Segment, u8>(lines.segments()));
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("debug lines"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.segments.buffer().as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(position),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: present.as_entire_binding(),
                },
            ],
        })
    }

    /// Draws `count` segments in `pass`, which is bound to the target.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &wgpu::BindGroup,
        group: &wgpu::BindGroup,
        count: u32,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, group, &[]);
        pass.draw(0..6, 0..count);
    }
}
