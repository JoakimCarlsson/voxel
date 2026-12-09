//! The compute and render pipelines of the world passes and the layouts of
//! their second bind groups.

use wgpu::TextureFormat::{R32Uint, Rg32Uint, Rgba16Float, Rgba32Float, Rgba32Uint};

use crate::world::clouds::NOISE_FORMAT;
use crate::world::joined;
use crate::world::layout::{
    filtered_texture, filtering_sampler, layout, params_layout, sampled_texture, storage_buffer,
    storage_texture, storage_texture_3d, uniform_buffer,
};
use crate::world::shader::{
    ATMOSPHERE, CLOUDS, COVER, FOG, FRAME, LIGHT_SAMPLE, LIGHTING, NOISE, PARTICLE_VOLUME, POST,
    REPROJECT, SKY, SKY_LIGHT, TONEMAP_CURVE, TRACE, WEATHER, module,
};

/// Threads along one side of a compute workgroup.
pub const WORKGROUP_SIDE: u32 = 8;

/// A compute pipeline with the layout of its second group.
pub struct ComputePass {
    /// What it is called.
    label: &'static str,
    /// The pipeline.
    pipeline: wgpu::ComputePipeline,
    /// The layout of group 1.
    layout: wgpu::BindGroupLayout,
}

impl ComputePass {
    /// Builds a pass from shader `parts`, with group 1 laid out as `entries`
    /// and, when `params` is set, a uniform group 2.
    fn new(
        device: &wgpu::Device,
        label: &'static str,
        parts: &[&str],
        frame_layout: &wgpu::BindGroupLayout,
        entries: &[wgpu::BindGroupLayoutEntry],
        params: Option<&wgpu::BindGroupLayout>,
    ) -> Self {
        let group_layout = layout(device, label, entries);
        let mut layouts = vec![Some(frame_layout), Some(&group_layout)];
        layouts.extend(params.map(Some));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &layouts,
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            module: &module(device, label, parts),
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            label,
            pipeline,
            layout: group_layout,
        }
    }

    /// The layout of group 1, to build its bind groups from.
    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// Runs the pass over `size` threads in a compute pass of its own.
    pub fn dispatch(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::BindGroup,
        group: &wgpu::BindGroup,
        params: Option<&wgpu::BindGroup>,
        size: (u32, u32),
    ) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(self.label),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, group, &[]);
        if let Some(params) = params {
            pass.set_bind_group(2, params, &[]);
        }
        pass.dispatch_workgroups(
            size.0.div_ceil(WORKGROUP_SIDE),
            size.1.div_ceil(WORKGROUP_SIDE),
            1,
        );
    }

    /// Runs the pass over `groups` workgroups.
    pub fn dispatch_groups(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::BindGroup,
        group: &wgpu::BindGroup,
        params: Option<&wgpu::BindGroup>,
        groups: (u32, u32, u32),
    ) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(self.label),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, group, &[]);
        if let Some(params) = params {
            pass.set_bind_group(2, params, &[]);
        }
        pass.dispatch_workgroups(groups.0, groups.1, groups.2);
    }

    /// Runs the pass as a single workgroup.
    pub fn dispatch_one(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::BindGroup,
        group: &wgpu::BindGroup,
    ) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(self.label),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
}

/// A render pipeline.
pub struct RasterPass {
    /// The pipeline.
    pub pipeline: wgpu::RenderPipeline,
}

/// Every pipeline of the world passes.
pub struct Pipelines {
    /// Draws grid boxes as back faces and traces primary rays into the G-buffer.
    pub primary: RasterPass,
    /// Draws far grid boxes as front faces, which the depth test can reject
    /// early; absent when the device cannot keep the early depth test.
    pub primary_front: Option<RasterPass>,
    /// Finds the lights that reach each tile of the screen.
    pub light_cluster: ComputePass,
    /// The shadow and ambient rays that light each surface.
    pub diffuse_light: ComputePass,
    /// Smooths the traced light over space and the last frame.
    pub denoise: ComputePass,
    /// The HDR composite.
    pub composite: ComputePass,
    /// Resolves the glass checkerboard.
    pub glass_resolve: ComputePass,
    /// Marks the pixels the history holds nothing of.
    pub disocclusion: ComputePass,
    /// Temporal anti-aliasing.
    pub taa: ComputePass,
    /// Motion blur.
    pub motion_blur: ComputePass,
    /// Measures the auto focus distance.
    pub dof_focus: ComputePass,
    /// Pairs the colour with its depth of field blur radius.
    pub dof_prepare: ComputePass,
    /// Gathers the depth of field blur.
    pub dof_gather: ComputePass,
    /// Bloom downsample.
    pub bloom_down: ComputePass,
    /// Bloom upsample.
    pub bloom_up: ComputePass,
    /// Smears the bloom sideways into a streak.
    pub bloom_streak: ComputePass,
    /// The exposure meter.
    pub exposure: ComputePass,
    /// Fills the cover map.
    pub cover_map: ComputePass,
    /// Traces mirror reflections of glossy surfaces.
    pub reflection: ComputePass,
    /// Generates the cloud noise.
    pub cloud_noise: ComputePass,
    /// Renders the shadow of the clouds on the ground.
    pub cloud_shadow: ComputePass,
    /// Marks the tiles of the cloud image that show sky.
    pub cloud_mask: ComputePass,
    /// Marches view rays through the clouds.
    pub cloud_march: ComputePass,
    /// Resolves the cloud march over time.
    pub cloud_resolve: ComputePass,
    /// Traces the light the fog scatters along each view ray.
    pub fog_light: ComputePass,
    /// Smooths the fog light over space and the last frame.
    pub fog_denoise: ComputePass,
    /// Exposure, tone curve and encoding to the target.
    pub tonemap: RasterPass,
    /// The layout of the tone map's group 1.
    pub tonemap_layout: wgpu::BindGroupLayout,
    /// The layout of a one uniform group.
    pub params: wgpu::BindGroupLayout,
}

/// The formats of the G-buffer attachments, in the order the primary and
/// foliage passes write them.
pub const GBUFFER_FORMATS: [wgpu::TextureFormat; 4] = [
    Rgba32Float,
    Rgba16Float,
    R32Uint,
    wgpu::TextureFormat::Rg8Unorm,
];

impl Pipelines {
    /// Builds every pipeline for a final target of `format`. The pipelines
    /// whose shaders walk the world take the driver the better part of a
    /// second each to compile, so each of them is built on a thread of its
    /// own while the calling one builds the rest.
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        early_depth: bool,
    ) -> Self {
        let params = params_layout(device);
        let read = |binding| sampled_texture(binding, false);
        let read_uint = |binding| sampled_texture(binding, true);
        let write = |binding| storage_texture(binding, Rgba16Float);
        let (tonemap, tonemap_layout) = Self::tonemap(device, frame_layout, format);
        let light_parts = [FRAME, TRACE, NOISE, LIGHTING, LIGHT_SAMPLE, PARTICLE_VOLUME];
        std::thread::scope(|scope| {
            let primary = scope.spawn(|| Self::primary(device, frame_layout, false));
            let primary_front =
                early_depth.then(|| scope.spawn(|| Self::primary(device, frame_layout, true)));
            let diffuse_light = scope.spawn(|| {
                ComputePass::new(
                    device,
                    "diffuse light",
                    &[
                        &light_parts[..],
                        &[include_str!("../shaders/diffuse_light.wgsl")],
                    ]
                    .concat(),
                    frame_layout,
                    &[
                        read(0),
                        read_uint(1),
                        write(2),
                        storage_buffer(3, wgpu::ShaderStages::COMPUTE, false),
                    ],
                    None,
                )
            });
            let composite = scope.spawn(|| {
                ComputePass::new(
                    device,
                    "composite",
                    &[
                        FRAME,
                        TRACE,
                        SKY_LIGHT,
                        NOISE,
                        LIGHTING,
                        LIGHT_SAMPLE,
                        ATMOSPHERE,
                        SKY,
                        FOG,
                        include_str!("../shaders/water_shade.wgsl"),
                        include_str!("../shaders/composite.wgsl"),
                    ],
                    frame_layout,
                    &[
                        read(0),
                        read(1),
                        read(2),
                        read(3),
                        read_uint(4),
                        read(5),
                        read(6),
                        write(7),
                        read(8),
                        read(9),
                        read(10),
                        write(11),
                        write(12),
                        read(13),
                        read(14),
                    ],
                    None,
                )
            });
            let cover_map = scope.spawn(|| {
                ComputePass::new(
                    device,
                    "cover map",
                    &[FRAME, TRACE, include_str!("../shaders/cover_map_pass.wgsl")],
                    frame_layout,
                    &[storage_texture(0, wgpu::TextureFormat::R32Float)],
                    None,
                )
            });
            let reflection = scope.spawn(|| {
                ComputePass::new(
                    device,
                    "reflection",
                    &[
                        FRAME,
                        TRACE,
                        SKY_LIGHT,
                        NOISE,
                        LIGHTING,
                        LIGHT_SAMPLE,
                        ATMOSPHERE,
                        SKY,
                        FOG,
                        include_str!("../shaders/reflection.wgsl"),
                    ],
                    frame_layout,
                    &[
                        read(0),
                        read_uint(1),
                        read(2),
                        read(3),
                        read(4),
                        write(5),
                        write(6),
                    ],
                    None,
                )
            });
            let cloud_march = scope.spawn(|| {
                ComputePass::new(
                    device,
                    "cloud march",
                    &[
                        FRAME,
                        NOISE,
                        ATMOSPHERE,
                        CLOUDS,
                        include_str!("../shaders/cloud_march.wgsl"),
                    ],
                    frame_layout,
                    &[
                        filtered_texture(0, wgpu::TextureViewDimension::D3),
                        filtered_texture(1, wgpu::TextureViewDimension::D3),
                        filtered_texture(2, wgpu::TextureViewDimension::D2),
                        filtering_sampler(3),
                        write(4),
                        write(5),
                        read_uint(6),
                    ],
                    None,
                )
            });
            let fog_light = scope.spawn(|| {
                ComputePass::new(
                    device,
                    "fog light",
                    &[
                        FRAME,
                        TRACE,
                        NOISE,
                        LIGHTING,
                        LIGHT_SAMPLE,
                        PARTICLE_VOLUME,
                        FOG,
                        include_str!("../shaders/fog_light.wgsl"),
                    ],
                    frame_layout,
                    &[read(0), write(1)],
                    None,
                )
            });
            Self {
                primary: joined(primary),
                primary_front: primary_front.map(joined),
                light_cluster: ComputePass::new(
                    device,
                    "light cluster",
                    &[FRAME, include_str!("../shaders/light_cluster.wgsl")],
                    frame_layout,
                    &[read(0)],
                    None,
                ),
                diffuse_light: joined(diffuse_light),
                denoise: ComputePass::new(
                    device,
                    "denoise",
                    &[FRAME, NOISE, include_str!("../shaders/denoise.wgsl")],
                    frame_layout,
                    &[
                        read(0),
                        read_uint(1),
                        read(2),
                        read(3),
                        read_uint(4),
                        write(5),
                        storage_texture(6, Rgba32Uint),
                        write(7),
                    ],
                    None,
                ),
                composite: joined(composite),
                glass_resolve: ComputePass::new(
                    device,
                    "glass resolve",
                    &[FRAME, include_str!("../shaders/glass_resolve.wgsl")],
                    frame_layout,
                    &[read(0), read(1), read(2), write(3), read(4)],
                    None,
                ),
                disocclusion: ComputePass::new(
                    device,
                    "disocclusion",
                    &[
                        FRAME,
                        REPROJECT,
                        include_str!("../shaders/disocclusion.wgsl"),
                    ],
                    frame_layout,
                    &[
                        read(0),
                        read_uint(1),
                        read_uint(2),
                        storage_texture(3, R32Uint),
                    ],
                    None,
                ),
                taa: ComputePass::new(
                    device,
                    "taa",
                    &[FRAME, REPROJECT, include_str!("../shaders/taa.wgsl")],
                    frame_layout,
                    &[
                        read(0),
                        read_uint(1),
                        read(2),
                        read(3),
                        read_uint(4),
                        write(5),
                        storage_texture(6, Rg32Uint),
                        read(7),
                        read_uint(8),
                    ],
                    None,
                ),
                motion_blur: ComputePass::new(
                    device,
                    "motion blur",
                    &[FRAME, POST, include_str!("../shaders/motion_blur.wgsl")],
                    frame_layout,
                    &[read(0), read(1), read_uint(2), write(3)],
                    Some(&params),
                ),
                dof_focus: ComputePass::new(
                    device,
                    "dof focus",
                    &[FRAME, POST, include_str!("../shaders/dof_focus.wgsl")],
                    frame_layout,
                    &[
                        read(0),
                        storage_buffer(1, wgpu::ShaderStages::COMPUTE, false),
                    ],
                    Some(&params),
                ),
                dof_prepare: ComputePass::new(
                    device,
                    "dof prepare",
                    &[FRAME, POST, include_str!("../shaders/dof_prepare.wgsl")],
                    frame_layout,
                    &[
                        read(0),
                        read(1),
                        storage_buffer(2, wgpu::ShaderStages::COMPUTE, true),
                        write(3),
                    ],
                    Some(&params),
                ),
                dof_gather: ComputePass::new(
                    device,
                    "dof gather",
                    &[
                        FRAME,
                        NOISE,
                        POST,
                        include_str!("../shaders/dof_gather.wgsl"),
                    ],
                    frame_layout,
                    &[read(0), write(1)],
                    Some(&params),
                ),
                bloom_down: ComputePass::new(
                    device,
                    "bloom down",
                    &[FRAME, include_str!("../shaders/bloom_down.wgsl")],
                    frame_layout,
                    &[read(0), write(1)],
                    Some(&params),
                ),
                bloom_up: ComputePass::new(
                    device,
                    "bloom up",
                    &[FRAME, include_str!("../shaders/bloom_up.wgsl")],
                    frame_layout,
                    &[read(0), read(1), write(2)],
                    None,
                ),
                bloom_streak: ComputePass::new(
                    device,
                    "bloom streak",
                    &[include_str!("../shaders/bloom_streak.wgsl")],
                    frame_layout,
                    &[read(0), write(1)],
                    None,
                ),
                exposure: ComputePass::new(
                    device,
                    "exposure",
                    &[FRAME, include_str!("../shaders/exposure.wgsl")],
                    frame_layout,
                    &[
                        read(0),
                        storage_buffer(1, wgpu::ShaderStages::COMPUTE, false),
                    ],
                    None,
                ),
                cover_map: joined(cover_map),
                reflection: joined(reflection),
                cloud_noise: ComputePass::new(
                    device,
                    "cloud noise",
                    &[include_str!("../shaders/cloud_noise.wgsl")],
                    frame_layout,
                    &[
                        storage_texture_3d(0, NOISE_FORMAT),
                        storage_texture_3d(1, NOISE_FORMAT),
                        storage_texture(2, NOISE_FORMAT),
                    ],
                    Some(&params),
                ),
                cloud_shadow: ComputePass::new(
                    device,
                    "cloud shadow",
                    &[
                        FRAME,
                        ATMOSPHERE,
                        CLOUDS,
                        include_str!("../shaders/cloud_shadow_pass.wgsl"),
                    ],
                    frame_layout,
                    &[
                        filtered_texture(0, wgpu::TextureViewDimension::D3),
                        filtered_texture(1, wgpu::TextureViewDimension::D3),
                        filtered_texture(2, wgpu::TextureViewDimension::D2),
                        filtering_sampler(3),
                        storage_texture(4, wgpu::TextureFormat::R32Float),
                    ],
                    None,
                ),
                cloud_mask: ComputePass::new(
                    device,
                    "cloud mask",
                    &[FRAME, include_str!("../shaders/cloud_mask.wgsl")],
                    frame_layout,
                    &[read(0), storage_texture(1, R32Uint)],
                    None,
                ),
                cloud_march: joined(cloud_march),
                cloud_resolve: ComputePass::new(
                    device,
                    "cloud resolve",
                    &[FRAME, include_str!("../shaders/cloud_resolve.wgsl")],
                    frame_layout,
                    &[
                        read(0),
                        read(1),
                        read(2),
                        read(3),
                        write(4),
                        write(5),
                        write(6),
                        write(7),
                    ],
                    None,
                ),
                fog_light: joined(fog_light),
                fog_denoise: ComputePass::new(
                    device,
                    "fog denoise",
                    &[
                        FRAME,
                        NOISE,
                        FOG,
                        include_str!("../shaders/fog_denoise.wgsl"),
                    ],
                    frame_layout,
                    &[read(0), read_uint(1), read(2), read(3), write(4), write(5)],
                    None,
                ),
                tonemap,
                tonemap_layout,
                params,
            }
        })
    }

    /// Builds the pipeline that draws grid boxes into the G-buffer, as their
    /// front faces with an early depth test or as their back faces.
    fn primary(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        front: bool,
    ) -> RasterPass {
        let (label, entry, cull) = if front {
            ("primary front", "fs_front", wgpu::Face::Back)
        } else {
            ("primary", "fs_main", wgpu::Face::Front)
        };
        let front_entry = if front {
            include_str!("../shaders/primary_front.wgsl")
        } else {
            ""
        };
        let module = module(
            device,
            label,
            &[
                FRAME,
                TRACE,
                COVER,
                WEATHER,
                include_str!("../shaders/primary.wgsl"),
                front_entry,
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(frame_layout)],
            immediate_size: 0,
        });
        let targets: Vec<Option<wgpu::ColorTargetState>> = GBUFFER_FORMATS
            .iter()
            .map(|format| {
                Some(wgpu::ColorTargetState {
                    format: *format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            })
            .collect();
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(cull),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        RasterPass { pipeline }
    }

    /// Builds the pipeline that tone maps into a target of `format`.
    fn tonemap(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    ) -> (RasterPass, wgpu::BindGroupLayout) {
        let group_layout = layout(
            device,
            "tonemap",
            &[
                sampled_texture(0, false),
                sampled_texture(1, false),
                sampled_texture(2, false),
                uniform_buffer(3, wgpu::ShaderStages::FRAGMENT),
            ],
        );
        let module = module(
            device,
            "tonemap",
            &[
                FRAME,
                NOISE,
                COVER,
                WEATHER,
                TONEMAP_CURVE,
                include_str!("../shaders/tonemap.wgsl"),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tonemap"),
            bind_group_layouts: &[Some(frame_layout), Some(&group_layout)],
            immediate_size: 0,
        });
        let encode_srgb = if format.is_srgb() { 0.0 } else { 1.0 };
        let constants = [("ENCODE_SRGB", encode_srgb)];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tonemap"),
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
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        (RasterPass { pipeline }, group_layout)
    }
}
