//! The second bind groups of the world passes, built over one set of targets
//! and rebuilt when the targets are.

use crate::device::Gpu;
use crate::targets::{BLOOM_LEVELS, Targets};
use crate::world::clouds::{CloudNoise, DETAIL_SIZE, SHAPE_SIZE, WEATHER_SIZE};
use crate::world::layout::{texture_group, textures_and_buffer_group};
use crate::world::pipelines::Pipelines;

/// Bytes of the exposure meter: the log luminance and a valid marker.
pub const METER_BYTES: u64 = 8;

/// Bytes of the auto focus: the inverse focus distance and a measured marker.
const FOCUS_BYTES: u64 = 8;

/// The index of the groups that read the post colour among those that read
/// the finished colour, which are otherwise indexed by frame parity.
pub const POST_SOURCE: usize = 2;

/// A small uniform block and the group that binds it.
pub struct Params {
    /// The block.
    pub buffer: wgpu::Buffer,
    /// The group over it.
    pub group: wgpu::BindGroup,
}

impl Params {
    /// Creates a block of `size` bytes holding `contents`.
    fn new(gpu: &Gpu, pipelines: &Pipelines, size: u64, contents: &[u8]) -> Self {
        let device = &gpu.device;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pass params"),
            size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pass params"),
            layout: &pipelines.params,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        gpu.queue.write_buffer(&buffer, 0, contents);
        Self { buffer, group }
    }
}

/// The resources besides the targets that groups are built over.
#[derive(Clone, Copy)]
pub struct Resources<'a> {
    /// The cloud noise.
    pub noise: &'a CloudNoise,
    /// The view the cloud shadow pass writes.
    pub cloud_shadow: &'a wgpu::TextureView,
    /// The view the cover pass writes.
    pub cover: &'a wgpu::TextureView,
    /// The ray counters the visibility pass adds to.
    pub ray_stats: &'a wgpu::Buffer,
    /// The rectangle of the target the tone map fills.
    pub present: &'a wgpu::Buffer,
}

/// Every group the passes bind as group 1 or 2, by pass.
pub struct Bindings {
    /// For the light cluster pass.
    pub light_cluster: wgpu::BindGroup,
    /// For the lighting pass.
    pub lighting: wgpu::BindGroup,
    /// For the visibility pass.
    pub visibility: wgpu::BindGroup,
    /// For the temporal pass, by frame parity.
    pub temporal: [wgpu::BindGroup; 2],
    /// For the a-trous iterations: filter B to A, then A to B.
    pub atrous: [wgpu::BindGroup; 2],
    /// The step size of each a-trous iteration.
    pub atrous_params: [Params; 2],
    /// For the composite.
    pub composite: wgpu::BindGroup,
    /// For the glass resolve.
    pub glass_resolve: wgpu::BindGroup,
    /// For the disocclusion mask, by frame parity.
    pub disocclusion: [wgpu::BindGroup; 2],
    /// For temporal anti-aliasing, by frame parity.
    pub taa: [wgpu::BindGroup; 2],
    /// For the exposure meter, by frame parity.
    pub exposure: [wgpu::BindGroup; 2],
    /// For motion blur, by frame parity.
    pub motion_blur: [wgpu::BindGroup; 2],
    /// For the auto focus.
    pub dof_focus: wgpu::BindGroup,
    /// For the depth of field preparation, by finished colour source.
    pub dof_prepare: [wgpu::BindGroup; 3],
    /// For the depth of field gather.
    pub dof_gather: wgpu::BindGroup,
    /// The block the depth of field and motion blur passes read.
    pub post_params: Params,
    /// For the first bloom downsample level, by finished colour source.
    pub bloom_extract: [wgpu::BindGroup; 3],
    /// For each bloom downsample level after the first.
    pub bloom_down: Vec<wgpu::BindGroup>,
    /// The threshold and mode of each bloom downsample level.
    pub bloom_params: Vec<Params>,
    /// For each bloom upsample level.
    pub bloom_up: Vec<wgpu::BindGroup>,
    /// For the cover map pass.
    pub cover_map: wgpu::BindGroup,
    /// For the reflection pass.
    pub reflection: wgpu::BindGroup,
    /// For the cloud noise generation.
    pub cloud_noise: wgpu::BindGroup,
    /// The mode and size of each noise generation: shape, detail, weather.
    pub cloud_noise_params: [Params; 3],
    /// For the cloud shadow pass.
    pub cloud_shadow: wgpu::BindGroup,
    /// For the cloud march.
    pub cloud_march: wgpu::BindGroup,
    /// For the cloud resolve, by frame parity.
    pub cloud_resolve: [wgpu::BindGroup; 2],
    /// For the fog froxel injection, by frame parity.
    pub fog_inject: [wgpu::BindGroup; 2],
    /// For the fog integration, by frame parity.
    pub fog_integrate: [wgpu::BindGroup; 2],
    /// For the tone map, by finished colour source.
    pub tonemap: [wgpu::BindGroup; 3],
    /// The exposure meter's output.
    pub meter: wgpu::Buffer,
    /// The meter copied where the CPU can read it.
    pub meter_readback: wgpu::Buffer,
}

impl Bindings {
    /// Builds the groups over `targets`.
    pub fn new(
        gpu: &Gpu,
        pipelines: &Pipelines,
        targets: &Targets,
        resources: Resources<'_>,
    ) -> Self {
        let Resources {
            noise,
            cloud_shadow,
            cover,
            ray_stats,
            present,
        } = resources;
        let device = &gpu.device;
        let t = targets;
        let lighting = texture_group(
            device,
            "lighting",
            pipelines.lighting.layout(),
            &[
                &t.position.view,
                &t.surface.view,
                &t.material.view,
                &t.irradiance.view,
                &t.specular.view,
            ],
        );
        let light_cluster = texture_group(
            device,
            "light cluster",
            pipelines.light_cluster.layout(),
            &[&t.position.view],
        );
        let visibility = textures_and_buffer_group(
            device,
            "visibility",
            pipelines.visibility.layout(),
            &[
                &t.position.view,
                &t.surface.view,
                &t.material.view,
                &t.visibility_noisy.view,
            ],
            ray_stats,
        );
        let temporal = [0, 1].map(|parity| {
            texture_group(
                device,
                "temporal",
                pipelines.temporal.layout(),
                &[
                    &t.position.view,
                    &t.surface.view,
                    &t.visibility_noisy.view,
                    &t.history_visibility.previous(parity).view,
                    &t.history_meta.previous(parity).view,
                    &t.history_visibility.current(parity).view,
                    &t.history_meta.current(parity).view,
                    &t.filter_b.view,
                ],
            )
        });
        let atrous =
            [(&t.filter_b, &t.filter_a), (&t.filter_a, &t.filter_b)].map(|(input, output)| {
                texture_group(
                    device,
                    "atrous",
                    pipelines.atrous.layout(),
                    &[&input.view, &output.view, &t.position.view, &t.surface.view],
                )
            });
        let atrous_params = [1i32, 2]
            .map(|step| Params::new(gpu, pipelines, 16, bytemuck::bytes_of(&[step, 0, 0, 0])));
        let composite = texture_group(
            device,
            "composite",
            pipelines.composite.layout(),
            &[
                &t.position.view,
                &t.albedo.view,
                &t.material.view,
                &t.irradiance.view,
                &t.specular.view,
                &t.filter_b.view,
                &t.surface.view,
                &t.particles.view,
                &t.fog_light.view,
                &t.color_current.view,
                &t.cloud_resolved_light.view,
                &t.cloud_resolved_visibility.view,
                &t.reflection.view,
                &t.glass_tint.view,
                &t.glass_front.view,
                &t.water_surface.view,
                &t.water_flow.view,
            ],
        );
        let cover_map = texture_group(device, "cover map", pipelines.cover_map.layout(), &[cover]);
        let reflection = texture_group(
            device,
            "reflection",
            pipelines.reflection.layout(),
            &[
                &t.position.view,
                &t.surface.view,
                &t.material.view,
                &t.reflection.view,
            ],
        );
        let glass_resolve = texture_group(
            device,
            "glass resolve",
            pipelines.glass_resolve.layout(),
            &[
                &t.color_current.view,
                &t.glass_tint.view,
                &t.glass_front.view,
                &t.color_resolved.view,
                &t.position.view,
            ],
        );
        let disocclusion = [0, 1].map(|parity| {
            texture_group(
                device,
                "disocclusion",
                pipelines.disocclusion.layout(),
                &[
                    &t.position.view,
                    &t.surface.view,
                    &t.color_meta.previous(parity).view,
                    &t.disocclusion.view,
                ],
            )
        });
        let taa = [0, 1].map(|parity| {
            texture_group(
                device,
                "taa",
                pipelines.taa.layout(),
                &[
                    &t.position.view,
                    &t.surface.view,
                    &t.color_resolved.view,
                    &t.color_history.previous(parity).view,
                    &t.color_meta.previous(parity).view,
                    &t.color_history.current(parity).view,
                    &t.color_meta.current(parity).view,
                    &t.particles.view,
                    &t.disocclusion.view,
                ],
            )
        });
        let meter = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exposure meter"),
            size: METER_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let meter_readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exposure meter readback"),
            size: METER_BYTES,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let exposure = [0, 1].map(|parity| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("exposure"),
                layout: pipelines.exposure.layout(),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &t.color_history.current(parity).view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: meter.as_entire_binding(),
                    },
                ],
            })
        });
        let finished = [
            &t.color_history.current(0).view,
            &t.color_history.current(1).view,
            &t.post_color.view,
        ];
        let motion_blur = [0, 1].map(|parity| {
            texture_group(
                device,
                "motion blur",
                pipelines.motion_blur.layout(),
                &[
                    finished[parity],
                    &t.position.view,
                    &t.surface.view,
                    &t.post_color.view,
                ],
            )
        });
        let focus = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("auto focus"),
            size: FOCUS_BYTES,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let dof_focus = textures_and_buffer_group(
            device,
            "dof focus",
            pipelines.dof_focus.layout(),
            &[&t.position.view],
            &focus,
        );
        let dof_prepare = finished.map(|source| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("dof prepare"),
                layout: pipelines.dof_prepare.layout(),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(source),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&t.position.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: focus.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&t.dof_input.view),
                    },
                ],
            })
        });
        let dof_gather = texture_group(
            device,
            "dof gather",
            pipelines.dof_gather.layout(),
            &[&t.dof_input.view, &t.post_color.view],
        );
        let post_params = Params::new(gpu, pipelines, 32, &[0; 32]);
        let bloom_extract = finished.map(|source| {
            texture_group(
                device,
                "bloom down",
                pipelines.bloom_down.layout(),
                &[source, &t.bloom_down[0].view],
            )
        });
        let bloom_down = (1..BLOOM_LEVELS)
            .map(|level| {
                texture_group(
                    device,
                    "bloom down",
                    pipelines.bloom_down.layout(),
                    &[&t.bloom_down[level - 1].view, &t.bloom_down[level].view],
                )
            })
            .collect();
        let bloom_params = (0..BLOOM_LEVELS)
            .map(|_| Params::new(gpu, pipelines, 16, &[0; 16]))
            .collect();
        let bloom_up = (0..BLOOM_LEVELS - 1)
            .map(|level| {
                let low = if level + 2 == BLOOM_LEVELS {
                    &t.bloom_down[level + 1]
                } else {
                    &t.bloom_up[level + 1]
                };
                texture_group(
                    device,
                    "bloom up",
                    pipelines.bloom_up.layout(),
                    &[
                        &low.view,
                        &t.bloom_down[level].view,
                        &t.bloom_up[level].view,
                    ],
                )
            })
            .collect();
        let tonemap = finished.map(|source| {
            textures_and_buffer_group(
                device,
                "tonemap",
                &pipelines.tonemap_layout,
                &[source, &t.bloom_up[0].view, &t.weather_layer.view],
                present,
            )
        });
        let fog_inject = [0, 1].map(|parity| {
            texture_group(
                device,
                "fog inject",
                pipelines.fog_inject.layout(),
                &[
                    &t.fog_froxels.previous(parity).view,
                    &t.fog_froxels.current(parity).view,
                    &t.position.view,
                ],
            )
        });
        let fog_integrate = [0, 1].map(|parity| {
            texture_group(
                device,
                "fog integrate",
                pipelines.fog_integrate.layout(),
                &[&t.fog_froxels.current(parity).view, &t.fog_light.view],
            )
        });
        let cloud_noise = texture_group(
            device,
            "cloud noise",
            pipelines.cloud_noise.layout(),
            &[&noise.shape.view, &noise.detail.view, &noise.weather.view],
        );
        let noise_params = |mode: u32, size: u32| {
            Params::new(gpu, pipelines, 16, bytemuck::bytes_of(&[mode, size, 0, 0]))
        };
        let cloud_noise_params = [
            noise_params(0, SHAPE_SIZE),
            noise_params(1, DETAIL_SIZE),
            noise_params(2, WEATHER_SIZE),
        ];
        let sampled =
            |layout: &wgpu::BindGroupLayout, label: &str, output: &[&wgpu::TextureView]| {
                let mut entries = vec![
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&noise.shape.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&noise.detail.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&noise.weather.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&noise.sampler),
                    },
                ];
                entries.extend(output.iter().enumerate().map(|(index, view)| {
                    wgpu::BindGroupEntry {
                        binding: 4 + index as u32,
                        resource: wgpu::BindingResource::TextureView(view),
                    }
                }));
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout,
                    entries: &entries,
                })
            };
        let cloud_shadow = sampled(
            pipelines.cloud_shadow.layout(),
            "cloud shadow",
            &[cloud_shadow],
        );
        let cloud_march = sampled(
            pipelines.cloud_march.layout(),
            "cloud march",
            &[&t.cloud_light.view, &t.cloud_sky_visibility.view],
        );
        let cloud_resolve = [0, 1].map(|parity| {
            texture_group(
                device,
                "cloud resolve",
                pipelines.cloud_resolve.layout(),
                &[
                    &t.cloud_light.view,
                    &t.cloud_sky_visibility.view,
                    &t.cloud_history_light.previous(parity).view,
                    &t.cloud_history_visibility.previous(parity).view,
                    &t.cloud_history_light.current(parity).view,
                    &t.cloud_history_visibility.current(parity).view,
                    &t.cloud_resolved_light.view,
                    &t.cloud_resolved_visibility.view,
                ],
            )
        });
        Self {
            light_cluster,
            cover_map,
            reflection,
            cloud_noise,
            cloud_noise_params,
            cloud_shadow,
            cloud_march,
            cloud_resolve,
            fog_inject,
            fog_integrate,
            lighting,
            visibility,
            temporal,
            atrous,
            atrous_params,
            composite,
            glass_resolve,
            disocclusion,
            taa,
            exposure,
            motion_blur,
            dof_focus,
            dof_prepare,
            dof_gather,
            post_params,
            bloom_extract,
            bloom_down,
            bloom_params,
            bloom_up,
            tonemap,
            meter,
            meter_readback,
        }
    }
}
