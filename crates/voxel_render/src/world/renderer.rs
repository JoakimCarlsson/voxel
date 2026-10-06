//! The renderer and the recording of one frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use voxel_math::Vec3;

use crate::clouds::{CLOUD_SHADOW_SIZE, advance_cloud_offset};
use crate::destination::{Backdrop, Output, PresentRect};
use crate::device::Gpu;
use crate::frame::{ExposureMode, ParticleLayer as Layer, RenderFrame};
use crate::targets::{BLOOM_LEVELS, Targets};
use crate::uniforms::{
    FrameHistory, adapt_exposure, auto_exposure_factor, jittered_view_projection,
};
use crate::world::bindings::{Bindings, METER_BYTES, POST_SOURCE};

use crate::weather::{COVER_MAP_SIZE, FLAG_COVER, FLAG_SHARP, FLAG_SURFACE, weather_flags};
use crate::world::bindings::Resources;
use crate::world::clouds::{CloudNoise, DETAIL_SIZE, SHAPE_SIZE, WEATHER_SIZE};
use crate::world::debug::LinePass;
use crate::world::fog::{FogShadowConstants, FogVolume};
use crate::world::frame_buffers::{FrameBuffers, UploadOptions};
use crate::world::particles::{ParticleBatch, ParticlePass};
use crate::world::pipelines::Pipelines;
use crate::world::profile::{GpuProfile, Timings, ZoneRecorder};

/// The a-trous step sizes of the two iterations.
const ATROUS_ITERATIONS: usize = 2;

/// How fast the auto focus eases toward the measured distance, per second.
const FOCUS_SPEED: f32 = 6.0;

/// The longest motion blur streak as a share of the image height.
const MAX_MOTION_SHARE: f32 = 0.04;

/// The block the depth of field and motion blur passes read.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PostParams {
    /// Inverse of the manual focus distance.
    focus_inverse: f32,
    /// One when the measured focus is used.
    auto_focus: u32,
    /// Blur radius in pixels per dioptre away from the focus.
    blur_scale: f32,
    /// Largest blur radius in pixels.
    max_radius: f32,
    /// Share of the way the auto focus eases toward the measured distance this frame.
    focus_blend: f32,
    /// Share of a frame the shutter stays open.
    shutter: f32,
    /// Longest motion blur streak in pixels.
    max_motion: f32,
    /// Padding to 32 bytes.
    padding: u32,
}

/// The post effects a frame runs.
#[derive(Clone, Copy)]
struct PostPlan {
    /// Whether motion blur runs.
    motion_blur: bool,
    /// Whether depth of field runs.
    depth_of_field: bool,
    /// Whether the depth of field measures its focus.
    auto_focus: bool,
}

impl PostPlan {
    /// The effects the environment of `frame` turns on.
    fn of(frame: &RenderFrame<'_>) -> Self {
        let environment = &frame.environment;
        let depth_of_field = &environment.depth_of_field;
        let motion_blur = &environment.motion_blur;
        let dof = depth_of_field.enabled && depth_of_field.aperture > 0.0;
        Self {
            motion_blur: motion_blur.enabled && motion_blur.shutter > 0.0,
            depth_of_field: dof,
            auto_focus: dof && depth_of_field.auto_focus,
        }
    }

    /// Whether any effect writes the post colour.
    fn any(self) -> bool {
        self.motion_blur || self.depth_of_field
    }
}

/// The block a bloom downsample level reads.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BloomParams {
    /// Brightness where bloom starts.
    threshold: f32,
    /// One on the level that extracts bright pixels.
    extract_bright: u32,
    /// Padding to 16 bytes.
    padding: [u32; 2],
}

/// What the fog passes do in a frame.
#[derive(Clone, Copy)]
struct FogPlan {
    /// The block both fog passes read, with the slab's first layer.
    slab: FogShadowConstants,
    /// Layer groups the sun visibility pass covers; none when the volume is off.
    groups: u32,
}

/// Where the exposure meter's readback stands.
enum Meter {
    /// Nothing is being read back.
    Idle,
    /// A readback was requested and completes when the flag is set.
    Pending(Arc<AtomicBool>),
}

/// Renders a [`RenderFrame`] into a texture.
pub struct WorldRenderer {
    /// The buffers every pass reads.
    buffers: FrameBuffers,
    /// The pipelines.
    pipelines: Pipelines,
    /// The particle passes.
    particles: ParticlePass,
    /// The baked sun visibility fog marches read.
    fog_volume: FogVolume,
    /// The cloud noise.
    cloud_noise: CloudNoise,
    /// The fog volume and cloud noise generations the bindings were built over.
    bound_generation: (u32, u32),
    /// The images, once a frame has fixed their size.
    targets: Option<Targets>,
    /// The groups over the images.
    bindings: Option<Bindings>,
    /// What temporal passes carry between frames.
    history: FrameHistory,
    /// The exposure readback.
    meter: Meter,
    /// Draws debug lines over the tone mapped image.
    debug: LinePass,
    /// GPU zones and ray counters for a profile.
    profile: Timings,
    /// The rectangle of the target the tone map fills, as the shaders read it.
    present: wgpu::Buffer,
    /// Whether the last frame marched fog, so a frame that turns it off clears its history.
    fogged: bool,
    /// Whether the last frame drew clouds, so their history may be reprojected.
    clouds_rendered: bool,
}

/// What a frame records besides the renderer's own state.
struct Recording<'a> {
    /// The frame.
    frame: &'a RenderFrame<'a>,
    /// Where it goes.
    output: &'a Output<'a>,
    /// The rectangle it fills.
    rect: PresentRect,
    /// Whether the exposure meter runs.
    wants_meter: bool,
    /// What the fog passes do.
    fog: Option<FogPlan>,
    /// The post effects that run.
    post: PostPlan,
    /// The group to draw the debug lines with and how many there are.
    debug: Option<(wgpu::BindGroup, u32)>,
}

impl WorldRenderer {
    /// Builds a renderer that draws into targets of `format`.
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let buffers = FrameBuffers::new(gpu);
        let pipelines = Pipelines::new(
            &gpu.device,
            buffers.layout(),
            format,
            gpu.has_early_depth_test(),
        );
        let present = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("present rectangle"),
            size: size_of::<[f32; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            debug: LinePass::new(&gpu.device, buffers.layout(), format),
            profile: Timings::new(gpu),
            present,
            fogged: false,
            clouds_rendered: false,
            particles: ParticlePass::new(gpu, buffers.layout()),
            buffers,
            pipelines,
            fog_volume: FogVolume::new(&gpu.device),
            cloud_noise: CloudNoise::new(&gpu.device),
            bound_generation: (0, 0),
            targets: None,
            bindings: None,
            history: FrameHistory::default(),
            meter: Meter::Idle,
        }
    }

    /// Frames rendered since the history was last reset.
    pub fn frame_index(&self) -> u32 {
        self.history.frame_index
    }

    /// Forgets every temporal history: the next frame starts accumulation,
    /// anti-aliasing, fog, clouds and exposure afresh, as after a resize.
    pub fn reset_history(&mut self) {
        self.history = FrameHistory::default();
        self.targets = None;
        self.bindings = None;
        self.meter = Meter::Idle;
        self.fogged = false;
        self.clouds_rendered = false;
    }

    /// Creates the images and groups for `extent` when it differs from the
    /// current size, and the groups again when the fog volume was replaced.
    fn ensure_targets(&mut self, gpu: &Gpu, extent: (u32, u32)) {
        let resized = self
            .targets
            .as_ref()
            .is_none_or(|targets| targets.extent != extent);
        if resized {
            self.targets = Some(Targets::new(&gpu.device, extent));
        }
        let generation = (self.fog_volume.generation, self.cloud_noise.generation);
        if resized || self.bindings.is_none() || self.bound_generation != generation {
            let Some(targets) = self.targets.as_ref() else {
                return;
            };
            let resources = Resources {
                fog: &self.fog_volume,
                noise: &self.cloud_noise,
                cloud_shadow: self.buffers.cloud_shadow_view(),
                cover: self.buffers.cover_view(),
                ray_stats: &self.profile.ray_stats,
                present: &self.present,
            };
            self.bindings = Some(Bindings::new(gpu, &self.pipelines, targets, resources));
            self.bound_generation = generation;
            self.meter = Meter::Idle;
        }
    }

    /// Adopts the exposure the meter measured, once its readback is complete;
    /// one frame in flight, as the renderer reads it after the fence.
    fn collect_exposure(&mut self, gpu: &Gpu, frame: &RenderFrame<'_>) {
        let Meter::Pending(ready) = &self.meter else {
            return;
        };
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        if !ready.load(Ordering::Acquire) {
            return;
        }
        self.meter = Meter::Idle;
        let Some(bindings) = self.bindings.as_ref() else {
            return;
        };
        let metered = bindings
            .meter_readback
            .slice(..)
            .get_mapped_range()
            .ok()
            .and_then(|mapped| {
                let values: &[f32] = bytemuck::cast_slice(&mapped);
                (values.len() >= 2 && values[1] > 0.0).then_some(values[0])
            });
        bindings.meter_readback.unmap();
        let environment = &frame.environment;
        if let Some(average) = metered
            && environment.exposure_mode == ExposureMode::Auto
        {
            self.history.auto_exposure = adapt_exposure(
                self.history.auto_exposure,
                average,
                frame.delta_seconds,
                &environment.auto_exposure,
            );
        }
    }

    /// Renders `frame` into all of `target`, which is `size` pixels, cleared
    /// to black first.
    pub fn render(
        &mut self,
        gpu: &Gpu,
        frame: &RenderFrame<'_>,
        target: &wgpu::TextureView,
        size: (u32, u32),
    ) {
        self.render_to(gpu, frame, Output::new(target, size));
    }

    /// Renders `frame` into `output`: at the frame's own extent, whatever the
    /// size of the target, filling the output's rectangle of it. The exposure
    /// the meter measured in the frame before is waited for when there is
    /// one; keeping a single frame in flight is the caller's, which waits for
    /// the GPU before each frame as the renderer waited on its fence.
    pub fn render_to(&mut self, gpu: &Gpu, frame: &RenderFrame<'_>, output: Output<'_>) {
        let extent = (frame.extent.width.max(1), frame.extent.height.max(1));
        let profiled = output.profile;
        self.profile.collect(gpu, false);
        let environment = &frame.environment;
        if environment.clouds.enabled {
            self.cloud_noise
                .sync_weather(gpu, environment.cloud_weather_map.as_ref());
        }
        let resized = self
            .targets
            .as_ref()
            .is_none_or(|targets| targets.extent != extent);
        self.collect_exposure(gpu, frame);
        if environment.exposure_mode != ExposureMode::Auto {
            self.history.auto_exposure = 0.0;
        }
        let offset = advance_cloud_offset(self.history.cloud_offset, frame);
        self.history.cloud_motion = offset - self.history.cloud_offset;
        self.history.cloud_offset = offset;
        self.history.cloud_history_valid =
            environment.clouds.enabled && self.clouds_rendered && !resized;
        if resized {
            self.history.frame_index = 0;
        }
        self.ensure_targets(gpu, extent);
        let Some(position) = self
            .targets
            .as_ref()
            .map(|targets| targets.position.view.clone())
        else {
            return;
        };
        self.particles
            .prepare(gpu, ParticleBatch::build(frame), &position);
        self.buffers.upload(
            gpu,
            frame,
            &self.history,
            self.particles.volume(),
            UploadOptions {
                particles_enabled: self.particles.draws_scene(),
                profile_rays: profiled.is_some(),
            },
        );
        let fog_plan = self.plan_fog(gpu, frame, extent);
        self.write_bloom_params(gpu, frame);
        self.write_post_params(gpu, frame);
        let rect = output.rect();
        gpu.queue.write_buffer(
            &self.present,
            0,
            bytemuck::bytes_of(&[
                rect.x as f32,
                rect.y as f32,
                rect.width as f32,
                rect.height as f32,
            ]),
        );

        let debug = output.debug.filter(|lines| !lines.is_empty()).map(|lines| {
            let group = self.debug.prepare(gpu, lines, &position, &self.present);
            (group, lines.len() as u32)
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("world frame"),
            });
        let mut zones = match profiled {
            Some(_) => self.profile.begin(gpu, &mut encoder),
            None => ZoneRecorder::disabled(),
        };
        let wants_meter =
            environment.exposure_mode == ExposureMode::Auto && matches!(self.meter, Meter::Idle);
        let recording = Recording {
            frame,
            output: &output,
            rect,
            wants_meter,
            fog: fog_plan,
            post: PostPlan::of(frame),
            debug,
        };
        self.record(&mut encoder, &recording, &mut zones);
        if let Some(frame_number) = profiled {
            self.profile.finish(&mut encoder, zones, frame_number);
        }
        gpu.queue.submit([encoder.finish()]);
        if profiled.is_some() {
            self.profile.submitted();
        }
        if environment.clouds.enabled {
            self.cloud_noise.needs_shapes = false;
            self.cloud_noise.needs_weather = false;
        }
        self.clouds_rendered = environment.clouds.enabled;
        if wants_meter {
            self.request_meter_readback();
        }
        self.history.view_projection = jittered_view_projection(frame, &self.history);
        self.history.camera_position = frame.camera.map_or(Vec3::ZERO, |camera| camera.position);
        self.history.frame_index = self.history.frame_index.wrapping_add(1);
    }

    /// Takes the GPU profiles of the profiled frames whose results have come
    /// back, without waiting for the GPU.
    pub fn take_profiles(&mut self, gpu: &Gpu) -> Vec<GpuProfile> {
        self.profile.collect(gpu, false);
        self.profile.take()
    }

    /// Waits for the results of every profiled frame still in flight and
    /// returns every profile not yet taken.
    pub fn finish_profile(&mut self, gpu: &Gpu) -> Vec<GpuProfile> {
        self.profile.flush(gpu);
        self.profile.take()
    }

    /// Chooses what the fog passes do this frame and writes their block. The
    /// fog volume may be replaced, in which case the groups are built again.
    /// A frame that turns fog off still runs the passes once, over a block
    /// without fog, which clears their history.
    fn plan_fog(
        &mut self,
        gpu: &Gpu,
        frame: &RenderFrame<'_>,
        extent: (u32, u32),
    ) -> Option<FogPlan> {
        let constants = FogShadowConstants::of(frame);
        let fog = &frame.environment.fog;
        let enabled = fog.enabled && fog.density > 0.0;
        let was_enabled = std::mem::replace(&mut self.fogged, enabled);
        if !enabled && !was_enabled {
            return None;
        }
        let (slab, groups) = if enabled {
            if self.fog_volume.ensure(&gpu.device, &constants) {
                self.ensure_targets(gpu, extent);
            }
            self.fog_volume
                .next_slab(&constants)
                .unwrap_or((constants, 0))
        } else {
            (constants, 0)
        };
        let bindings = self.bindings.as_ref()?;
        gpu.queue
            .write_buffer(&bindings.fog_params.buffer, 0, bytemuck::bytes_of(&slab));
        Some(FogPlan { slab, groups })
    }

    /// Records the cloud noise, on first use, and the shadow map the lights read.
    fn record_cloud_shadow(&self, encoder: &mut wgpu::CommandEncoder, bindings: &Bindings) {
        let group = self.buffers.group();
        let noise = &self.cloud_noise;
        let generate = |encoder: &mut wgpu::CommandEncoder, index: usize, size: u32| {
            self.pipelines.cloud_noise.dispatch_groups(
                encoder,
                group,
                &bindings.cloud_noise,
                Some(&bindings.cloud_noise_params[index].group),
                (
                    size.div_ceil(4),
                    size.div_ceil(4),
                    if index == 2 { 1 } else { size.div_ceil(4) },
                ),
            );
        };
        if noise.needs_shapes {
            generate(encoder, 0, SHAPE_SIZE);
            generate(encoder, 1, DETAIL_SIZE);
        }
        if noise.needs_weather {
            generate(encoder, 2, WEATHER_SIZE);
        }
        self.pipelines.cloud_shadow.dispatch(
            encoder,
            self.buffers.blank_group(),
            &bindings.cloud_shadow,
            None,
            (CLOUD_SHADOW_SIZE, CLOUD_SHADOW_SIZE),
        );
    }

    /// Records the cloud march and its resolve.
    fn record_clouds(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        bindings: &Bindings,
        parity: usize,
    ) {
        let group = self.buffers.group();
        self.pipelines.cloud_march.dispatch(
            encoder,
            group,
            &bindings.cloud_march,
            None,
            targets.cloud_extent,
        );
        self.pipelines.cloud_resolve.dispatch(
            encoder,
            group,
            &bindings.cloud_resolve[parity],
            None,
            targets.cloud_extent,
        );
    }

    /// Records the fog passes: the sun visibility slab, the march and the resolve.
    fn record_fog(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        zones: &mut ZoneRecorder,
        targets: &Targets,
        bindings: &Bindings,
        parity: usize,
        plan: FogPlan,
    ) {
        let group = self.buffers.group();
        let params = Some(&bindings.fog_params.group);
        zones.zone(encoder, "fog sun shadows", |encoder, _| {
            if plan.groups > 0 {
                self.pipelines.fog_shadow.dispatch_groups(
                    encoder,
                    group,
                    &bindings.fog_shadow,
                    params,
                    (
                        plan.slab.dims[0].div_ceil(4),
                        plan.slab.dims[1].div_ceil(4),
                        plan.groups,
                    ),
                );
            }
        });
        zones.zone(encoder, "fog march", |encoder, _| {
            self.pipelines.fog_march.dispatch(
                encoder,
                group,
                &bindings.fog_march,
                params,
                targets.fog_extent,
            );
        });
        zones.zone(encoder, "fog resolve", |encoder, _| {
            self.pipelines.fog_resolve.dispatch(
                encoder,
                group,
                &bindings.fog_resolve[parity],
                None,
                targets.fog_extent,
            );
        });
    }

    /// Writes the threshold and mode each bloom downsample level reads.
    fn write_bloom_params(&self, gpu: &Gpu, frame: &RenderFrame<'_>) {
        let environment = &frame.environment;
        let Some(bindings) = self.bindings.as_ref() else {
            return;
        };
        let threshold =
            environment.bloom_threshold / auto_exposure_factor(environment, &self.history);
        for (level, params) in bindings.bloom_params.iter().enumerate() {
            let contents = BloomParams {
                threshold,
                extract_bright: u32::from(level == 0),
                padding: [0; 2],
            };
            gpu.queue
                .write_buffer(&params.buffer, 0, bytemuck::bytes_of(&contents));
        }
    }

    /// Writes the block the depth of field and motion blur passes read.
    fn write_post_params(&self, gpu: &Gpu, frame: &RenderFrame<'_>) {
        let Some(bindings) = self.bindings.as_ref() else {
            return;
        };
        let environment = &frame.environment;
        let depth_of_field = &environment.depth_of_field;
        let height = frame.extent.height.max(1) as f32;
        let focus_blend = if self.history.frame_index == 0 {
            1.0
        } else {
            1.0 - (-FOCUS_SPEED * frame.delta_seconds.max(0.0)).exp()
        };
        let contents = PostParams {
            focus_inverse: 1.0 / depth_of_field.focus_distance.max(1e-3),
            auto_focus: u32::from(depth_of_field.auto_focus),
            blur_scale: depth_of_field.aperture * height,
            max_radius: depth_of_field.max_radius,
            focus_blend,
            shutter: environment.motion_blur.shutter,
            max_motion: MAX_MOTION_SHARE * height,
            padding: 0,
        };
        gpu.queue.write_buffer(
            &bindings.post_params.buffer,
            0,
            bytemuck::bytes_of(&contents),
        );
    }

    /// Records motion blur over the anti-aliased colour, then depth of field
    /// over the result, into the post colour.
    fn record_post(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        zones: &mut ZoneRecorder,
        targets: &Targets,
        bindings: &Bindings,
        parity: usize,
        plan: PostPlan,
    ) {
        let group = self.buffers.group();
        let params = Some(&bindings.post_params.group);
        let full = targets.extent;
        if plan.motion_blur {
            zones.zone(encoder, "motion blur", |encoder, _| {
                self.pipelines.motion_blur.dispatch(
                    encoder,
                    group,
                    &bindings.motion_blur[parity],
                    params,
                    full,
                );
            });
        }
        if plan.depth_of_field {
            zones.zone(encoder, "depth of field", |encoder, _| {
                if plan.auto_focus {
                    self.pipelines.dof_focus.dispatch_groups(
                        encoder,
                        group,
                        &bindings.dof_focus,
                        params,
                        (1, 1, 1),
                    );
                }
                let source = if plan.motion_blur {
                    POST_SOURCE
                } else {
                    parity
                };
                self.pipelines.dof_prepare.dispatch(
                    encoder,
                    group,
                    &bindings.dof_prepare[source],
                    params,
                    full,
                );
                self.pipelines.dof_gather.dispatch(
                    encoder,
                    group,
                    &bindings.dof_gather,
                    params,
                    full,
                );
            });
        }
    }

    /// Maps the readback buffer so the next frame can adopt the metered exposure.
    fn request_meter_readback(&mut self) {
        let ready = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&ready);
        let Some(bindings) = self.bindings.as_ref() else {
            return;
        };
        bindings
            .meter_readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                if result.is_ok() {
                    flag.store(true, Ordering::Release);
                }
            });
        self.meter = Meter::Pending(ready);
    }

    /// Records every pass of a frame.
    fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        recording: &Recording<'_>,
        zones: &mut ZoneRecorder,
    ) {
        let (Some(targets), Some(bindings)) = (self.targets.as_ref(), self.bindings.as_ref())
        else {
            return;
        };
        let pipelines = &self.pipelines;
        let group = self.buffers.group();
        let parity = (self.history.frame_index & 1) as usize;
        let frame = recording.frame;
        let settings = &frame.environment;
        let full = targets.extent;
        let visibility = targets.visibility_extent;

        let weather = weather_flags(frame);
        zones.zone(encoder, "world volume", |encoder, _| {
            self.buffers.world().record(encoder, group);
        });
        if settings.clouds.enabled {
            zones.zone(encoder, "cloud shadow", |encoder, _| {
                self.record_cloud_shadow(encoder, bindings);
            });
        }
        if weather & FLAG_COVER != 0 {
            zones.zone(encoder, "cover map", |encoder, _| {
                pipelines.cover_map.dispatch(
                    encoder,
                    self.buffers.blank_group(),
                    &bindings.cover_map,
                    None,
                    (COVER_MAP_SIZE, COVER_MAP_SIZE),
                );
            });
        }
        zones.zone(encoder, "primary", |encoder, _| {
            self.record_primary(encoder, targets);
        });
        zones.zone(encoder, "light clusters", |encoder, _| {
            let (tiles_x, tiles_y) = FrameBuffers::cluster_tiles(full);
            pipelines.light_cluster.dispatch_groups(
                encoder,
                group,
                &bindings.light_cluster,
                None,
                (tiles_x, tiles_y, 1),
            );
        });
        zones.zone(encoder, "lighting", |encoder, _| {
            pipelines
                .lighting
                .dispatch(encoder, group, &bindings.lighting, None, full);
        });
        zones.zone(encoder, "visibility", |encoder, _| {
            pipelines
                .visibility
                .dispatch(encoder, group, &bindings.visibility, None, visibility);
        });
        zones.zone(encoder, "temporal", |encoder, _| {
            pipelines.temporal.dispatch(
                encoder,
                group,
                &bindings.temporal[parity],
                None,
                visibility,
            );
        });
        zones.zone(encoder, "atrous", |encoder, _| {
            for iteration in 0..ATROUS_ITERATIONS {
                pipelines.atrous.dispatch(
                    encoder,
                    group,
                    &bindings.atrous[iteration],
                    Some(&bindings.atrous_params[iteration].group),
                    visibility,
                );
            }
        });
        if let Some(plan) = recording.fog {
            zones.zone(encoder, "fog", |encoder, zones| {
                self.record_fog(encoder, zones, targets, bindings, parity, plan);
            });
        }
        if settings.clouds.enabled {
            zones.zone(encoder, "clouds", |encoder, _| {
                self.record_clouds(encoder, targets, bindings, parity);
            });
        }
        zones.zone(encoder, "particles", |encoder, _| {
            if self.particles.draws_scene() {
                self.particles.record_light(encoder, group);
                self.particles.record_layer(
                    encoder,
                    group,
                    Layer::Scene,
                    &targets.particles.view,
                    &targets.depth.view,
                );
            }
        });
        if weather & FLAG_SURFACE != 0 {
            zones.zone(encoder, "reflections", |encoder, _| {
                pipelines.reflection.dispatch(
                    encoder,
                    group,
                    &bindings.reflection,
                    None,
                    visibility,
                );
            });
        }
        zones.zone(encoder, "composite hdr", |encoder, _| {
            pipelines
                .composite
                .dispatch(encoder, group, &bindings.composite, None, full);
        });
        zones.zone(encoder, "taa", |encoder, _| {
            pipelines
                .taa
                .dispatch(encoder, group, &bindings.taa[parity], None, full);
        });
        if recording.wants_meter {
            zones.zone(encoder, "exposure meter", |encoder, _| {
                pipelines
                    .exposure
                    .dispatch_one(encoder, group, &bindings.exposure[parity]);
                encoder.copy_buffer_to_buffer(
                    &bindings.meter,
                    0,
                    &bindings.meter_readback,
                    0,
                    METER_BYTES,
                );
            });
        }
        self.record_post(encoder, zones, targets, bindings, parity, recording.post);
        let source = if recording.post.any() {
            POST_SOURCE
        } else {
            parity
        };
        if settings.bloom_enabled && settings.bloom_intensity > 0.0 {
            zones.zone(encoder, "bloom", |encoder, _| {
                self.record_bloom(encoder, targets, bindings, source);
            });
        }
        if weather & FLAG_SHARP != 0 {
            zones.zone(encoder, "sharp particles", |encoder, _| {
                if self.particles.draws_sharp() && !self.particles.draws_scene() {
                    self.particles.record_light(encoder, group);
                }
                self.particles.record_layer(
                    encoder,
                    group,
                    Layer::Sharp,
                    &targets.weather_layer.view,
                    &targets.depth.view,
                );
            });
        }
        zones.zone(encoder, "composite", |encoder, _| {
            self.record_present(encoder, bindings, source, recording);
        });
    }

    /// Records the raster pass that traces primary rays into the G-buffer.
    fn record_primary(&self, encoder: &mut wgpu::CommandEncoder, targets: &Targets) {
        fn clear(image: &crate::targets::Image) -> wgpu::RenderPassColorAttachment<'_> {
            wgpu::RenderPassColorAttachment {
                view: &image.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("primary"),
            color_attachments: &[
                Some(clear(&targets.position)),
                Some(clear(&targets.albedo)),
                Some(clear(&targets.surface)),
                Some(clear(&targets.material)),
            ],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let drawn = self.buffers.drawn();
        let total = drawn.order.len() as u32;
        if total == 0 {
            return;
        }
        pass.set_bind_group(0, self.buffers.group(), &[]);
        match &self.pipelines.primary_front {
            Some(front) => {
                if drawn.far > 0 {
                    pass.set_pipeline(&front.pipeline);
                    pass.draw(0..36, 0..drawn.far);
                }
                if drawn.near() > 0 {
                    pass.set_pipeline(&self.pipelines.primary.pipeline);
                    pass.draw(0..36, drawn.far..total);
                }
            }
            None => {
                pass.set_pipeline(&self.pipelines.primary.pipeline);
                pass.draw(0..36, 0..total);
            }
        }
    }

    /// Records the bloom pyramid over the finished colour of `source`:
    /// downsample to the smallest level, then upsample back.
    fn record_bloom(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        bindings: &Bindings,
        source: usize,
    ) {
        for level in 0..BLOOM_LEVELS {
            let params = &bindings.bloom_params[level];
            let group = match level {
                0 => &bindings.bloom_extract[source],
                _ => &bindings.bloom_down[level - 1],
            };
            self.pipelines.bloom_down.dispatch(
                encoder,
                self.buffers.group(),
                group,
                Some(&params.group),
                targets.bloom_extent(level),
            );
        }
        for level in (0..BLOOM_LEVELS - 1).rev() {
            self.pipelines.bloom_up.dispatch(
                encoder,
                self.buffers.group(),
                &bindings.bloom_up[level],
                None,
                targets.bloom_extent(level),
            );
        }
    }

    /// Records the pass that tone maps the finished colour of `source` into
    /// the output's rectangle and draws the debug lines over it.
    fn record_present(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bindings: &Bindings,
        source: usize,
        recording: &Recording<'_>,
    ) {
        let rect = recording.rect;
        let load = match recording.output.backdrop {
            Backdrop::Clear(color) => wgpu::LoadOp::Clear(color),
            Backdrop::Keep => wgpu::LoadOp::Load,
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tonemap"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: recording.output.target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_viewport(
            rect.x as f32,
            rect.y as f32,
            rect.width as f32,
            rect.height as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(rect.x, rect.y, rect.width, rect.height);
        pass.set_pipeline(&self.pipelines.tonemap.pipeline);
        pass.set_bind_group(0, self.buffers.group(), &[]);
        pass.set_bind_group(1, &bindings.tonemap[source], &[]);
        pass.draw(0..3, 0..1);
        if let Some((group, count)) = &recording.debug {
            self.debug
                .draw(&mut pass, self.buffers.group(), group, *count);
        }
    }
}
