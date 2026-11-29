//! The pipelines and buffers that light and draw a particle batch.

use crate::frame::ParticleLayer as Layer;
use bytemuck::bytes_of;

use super::batch::{FieldDraw, ParticleBatch};
use super::gpu::GpuLighting;
use crate::device::Gpu;
use crate::world::grow_buffer::GrowBuffer;
use crate::world::layout::{layout, sampled_texture, storage_buffer, uniform_buffer};
use crate::world::shader::{
    COVER, FOG, FRAME, LIGHT_SAMPLE, LIGHTING, NOISE, PARTICLE, PARTICLE_ANALYTIC, PARTICLE_VOLUME,
    SKY_LIGHT, TRACE, module,
};

/// Particles lit by one compute workgroup.
const LIGHT_GROUP_SIZE: u32 = 64;

/// Vertices of one particle quad.
const QUAD_VERTICES: u32 = 6;

/// The image format the particle passes blend into.
pub const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The pipelines and buffers of the particle passes.
pub struct ParticlePass {
    /// The simulated particles.
    particles: GrowBuffer,
    /// The styles.
    styles: GrowBuffer,
    /// The harmonic lighting of each particle.
    lighting: GrowBuffer,
    /// The fields.
    fields: GrowBuffer,
    /// The particle count the light pass reads.
    count: wgpu::Buffer,
    /// The layout of the light pass's group.
    compute_layout: wgpu::BindGroupLayout,
    /// The layout of the draw passes' group.
    draw_layout: wgpu::BindGroupLayout,
    /// Lights each particle.
    light: wgpu::ComputePipeline,
    /// Draws simulated particles.
    draw: wgpu::RenderPipeline,
    /// Draws field particles.
    drop: wgpu::RenderPipeline,
    /// Draws field impacts.
    impact: wgpu::RenderPipeline,
    /// The group of the light pass, built for the current buffers.
    compute_group: Option<wgpu::BindGroup>,
    /// The group of the draw passes, built for the current buffers.
    draw_group: Option<wgpu::BindGroup>,
    /// What the frame being recorded draws.
    batch: ParticleBatch,
}

/// The blend that accumulates premultiplied radiance and transmittance.
fn blend_state() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

impl ParticlePass {
    /// Builds the pipelines over the frame's group layout.
    pub fn new(gpu: &Gpu, frame_layout: &wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let vertex_fragment = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let compute = wgpu::ShaderStages::COMPUTE;
        let compute_layout = layout(
            device,
            "particle light",
            &[
                storage_buffer(0, compute, true),
                storage_buffer(1, compute, true),
                storage_buffer(2, compute, false),
                uniform_buffer(3, compute),
            ],
        );
        let draw_layout = layout(
            device,
            "particle draw",
            &[
                storage_buffer(0, vertex_fragment, true),
                storage_buffer(1, vertex_fragment, true),
                storage_buffer(2, vertex_fragment, true),
                storage_buffer(3, wgpu::ShaderStages::VERTEX, true),
                sampled_texture(4, false),
            ],
        );
        let light_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("particle light"),
                bind_group_layouts: &[Some(frame_layout), Some(&compute_layout)],
                immediate_size: 0,
            });
        let draw_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particle draw"),
            bind_group_layouts: &[Some(frame_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let light = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("particle light"),
            layout: Some(&light_pipeline_layout),
            module: &module(
                device,
                "particle light",
                &[
                    FRAME,
                    TRACE,
                    SKY_LIGHT,
                    NOISE,
                    LIGHTING,
                    LIGHT_SAMPLE,
                    PARTICLE_VOLUME,
                    PARTICLE,
                    include_str!("../../shaders/particle_light.wgsl"),
                ],
            ),
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let particle_parts = [
            FRAME,
            TRACE,
            NOISE,
            LIGHTING,
            LIGHT_SAMPLE,
            PARTICLE,
            PARTICLE_ANALYTIC,
            include_str!("../../shaders/particle_draw.wgsl"),
        ];
        let field_parts = [
            FRAME,
            NOISE,
            LIGHTING,
            LIGHT_SAMPLE,
            COVER,
            FOG,
            PARTICLE,
            PARTICLE_ANALYTIC,
            include_str!("../../shaders/particle_field.wgsl"),
        ];
        let draw_module = module(device, "particle draw", &particle_parts);
        let field_module = module(device, "particle field", &field_parts);
        let build = |label: &str, module: &wgpu::ShaderModule, vertex: &str, fragment: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&draw_pipeline_layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: IMAGE_FORMAT,
                        blend: Some(blend_state()),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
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
            })
        };
        Self {
            particles: GrowBuffer::new(device, "particles"),
            styles: GrowBuffer::new(device, "particle styles"),
            lighting: GrowBuffer::new(device, "particle lighting"),
            fields: GrowBuffer::new(device, "particle fields"),
            count: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("particle count"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            draw: build("particle draw", &draw_module, "vs_main", "fs_main"),
            drop: build("particle drop", &field_module, "vs_drop", "fs_field"),
            impact: build("particle impact", &field_module, "vs_impact", "fs_field"),
            light,
            compute_layout,
            draw_layout,
            compute_group: None,
            draw_group: None,
            batch: ParticleBatch::default(),
        }
    }

    /// Takes the batch of a frame, uploads it and builds the groups over
    /// the buffers and the position image.
    pub fn prepare(&mut self, gpu: &Gpu, batch: ParticleBatch, position: &wgpu::TextureView) {
        self.batch = batch;
        let particle_count = self.batch.particles.len();
        self.fields
            .write(gpu, bytemuck::cast_slice(&self.batch.fields));
        self.particles
            .write(gpu, bytemuck::cast_slice(&self.batch.particles));
        self.styles
            .write(gpu, bytemuck::cast_slice(&self.batch.styles));
        self.lighting
            .reserve(gpu, (particle_count * size_of::<GpuLighting>()) as u64);
        gpu.queue
            .write_buffer(&self.count, 0, bytes_of(&[particle_count as u32, 0, 0, 0]));
        let device = &gpu.device;
        self.compute_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("particle light"),
            layout: &self.compute_layout,
            entries: &[
                self.entry(0, &self.particles),
                self.entry(1, &self.styles),
                self.entry(2, &self.lighting),
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: self.count.as_entire_binding(),
                },
            ],
        }));
        self.draw_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("particle draw"),
            layout: &self.draw_layout,
            entries: &[
                self.entry(0, &self.particles),
                self.entry(1, &self.styles),
                self.entry(2, &self.lighting),
                self.entry(3, &self.fields),
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(position),
                },
            ],
        }));
    }

    /// The group entry that binds `buffer` at `binding`.
    fn entry<'a>(&'a self, binding: u32, buffer: &'a GrowBuffer) -> wgpu::BindGroupEntry<'a> {
        wgpu::BindGroupEntry {
            binding,
            resource: buffer.buffer().as_entire_binding(),
        }
    }

    /// The smoke density volume of the batch.
    pub fn volume(&self) -> &super::batch::ParticleVolume {
        &self.batch.volume
    }

    /// Whether the scene layer draws anything.
    pub fn draws_scene(&self) -> bool {
        !self.batch.scene.is_empty()
    }

    /// Whether the sharp layer draws anything.
    pub fn draws_sharp(&self) -> bool {
        !self.batch.sharp.is_empty()
    }

    /// Lights every particle.
    pub fn record_light(&self, encoder: &mut wgpu::CommandEncoder, frame: &wgpu::BindGroup) {
        let count = self.batch.particles.len() as u32;
        let Some(group) = &self.compute_group else {
            return;
        };
        if count == 0 {
            return;
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("particle light"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.light);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, group, &[]);
        pass.dispatch_workgroups(count.div_ceil(LIGHT_GROUP_SIZE), 1, 1);
    }

    /// Draws a layer into `target`, cleared to no radiance and full transmittance,
    /// testing against `depth`. The depth is attached as writable although the
    /// pipeline never writes it: a read-only attachment is still stored at the
    /// end of the pass on Vulkan, which its read-only barrier does not cover.
    pub fn record_layer(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::BindGroup,
        layer: Layer,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) {
        let Some(group) = &self.draw_group else {
            return;
        };
        let batch = self.batch.layer(layer);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("particles"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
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
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, group, &[]);
        if batch.count > 0 {
            pass.set_pipeline(&self.draw);
            let first = batch.first * QUAD_VERTICES;
            pass.draw(first..first + batch.count * QUAD_VERTICES, 0..1);
        }
        let draw_fields = |pass: &mut wgpu::RenderPass<'_>,
                           pipeline: &wgpu::RenderPipeline,
                           draws: &[FieldDraw]| {
            if draws.is_empty() {
                return;
            }
            pass.set_pipeline(pipeline);
            for draw in draws {
                pass.draw(0..draw.quads * QUAD_VERTICES, draw.field..draw.field + 1);
            }
        };
        draw_fields(&mut pass, &self.drop, &batch.drops);
        draw_fields(&mut pass, &self.impact, &batch.impacts);
    }
}
