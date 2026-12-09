//! The renderer and the recording of one frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use voxel_math::Vec3;

use crate::clouds::{CLOUD_SHADOW_SIZE, advance_cloud_offset};
use crate::destination::{Backdrop, Output, PresentRect};
use crate::device::Gpu;
use crate::frame::{ExposureMode, ParticleLayer as Layer, RenderFrame, VoxelMemory};
use crate::targets::{BLOOM_LEVELS, CLOUD_TILE, Targets};
use crate::uniforms::{
    FrameHistory, adapt_exposure, auto_exposure_factor, jitter_of, jittered_view_projection,
};
use crate::world::bindings::{Bindings, METER_BYTES, POST_SOURCE};

use crate::weather::{COVER_MAP_SIZE, FLAG_COVER, FLAG_SHARP, weather_flags};
use crate::world::bindings::Resources;
use crate::world::clouds::{CloudNoise, DETAIL_SIZE, SHAPE_SIZE, WEATHER_SIZE};
use crate::world::debug::LinePass;
use crate::world::foliage::FoliagePass;
use crate::world::frame_buffers::{FrameBuffers, UploadOptions};
use crate::world::joined;
use crate::world::layout::frame_layout;
use crate::world::particles::{ParticleBatch, ParticlePass};
use crate::world::pipelines::Pipelines;
use crate::world::profile::{GpuProfile, Timings, ZoneRecorder};
use crate::world::water::WaterPass;

/// How fast the auto focus eases toward the measured distance, per second.
const FOCUS_SPEED: f32 = 12.0;

/// The longest motion blur streak as a share of the image height.
const MAX_MOTION_SHARE: f32 = 0.04;

/// The largest depth of field blur radius in pixels the gather is given: its
/// walk outward is compiled without a loop counter, so the radius it walks to
/// has to be finite.
const MAX_BLUR_RADIUS: f32 = 64.0;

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

/// The most of a pixel's exposed brightness over the bloom threshold that
/// blooms: a light source however bright adds as much glow as a surface this
/// far over the threshold.
const BLOOM_CEILING: f32 = 0.5;

/// The block a bloom downsample level reads.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BloomParams {
    /// Brightness where bloom starts.
    threshold: f32,
    /// One on the level that extracts bright pixels.
    extract_bright: u32,
    /// The most of a pixel's brightness over the threshold that blooms.
    ceiling: f32,
    /// Padding to 16 bytes.
    padding: u32,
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
    /// The foliage pass.
    foliage: FoliagePass,
    /// The water pass.
    water: WaterPass,
    /// The cloud noise.
    cloud_noise: CloudNoise,
    /// The cloud noise generation the bindings were built over.
    bound_generation: u32,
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
    /// Whether the last frame drew clouds, so their history may be reprojected.
    clouds_rendered: bool,
    /// The fog distance of the froxel volume the last frame drew, so its
    /// history may be reprojected; none when it drew no fog.
    fog_rendered: Option<f32>,
    /// The submission of the last frame's passes, which the next frame waits
    /// for before it adopts what that frame measured.
    submitted: Option<wgpu::SubmissionIndex>,
}

/// What a frame records besides the renderer's own state.
struct Recording<'a> {
    /// The frame.
    frame: &'a RenderFrame<'a>,
    /// Where it goes.
    output: &'a Output<'a>,
    /// The rectangle it fills.
    rect: PresentRect,
    /// Whether the fog passes run.
    fog: bool,
    /// The post effects that run.
    post: PostPlan,
    /// The group to draw the debug lines with and how many there are.
    debug: Option<(wgpu::BindGroup, u32)>,
}

/// A frame whose passes are recorded and not yet submitted.
pub struct RecordedFrame {
    /// The passes, finished: turning the recording into the commands of the
    /// backend is most of what recording costs.
    passes: wgpu::CommandBuffer,
    /// The GPU zones recorded so far, when the frame is profiled.
    zones: ZoneRecorder,
    /// The profile frame number the zones are filed under.
    profiled: Option<u64>,
    /// Whether the fog passes ran.
    fog: bool,
}

impl WorldRenderer {
    /// Builds a renderer that draws into targets of `format`. The buffers,
    /// the pipelines and the particle, foliage and water passes are built
    /// side by side on threads of their own: the time goes to the driver
    /// compiling their shaders, which it does as well for several at once.
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let layout = frame_layout(&gpu.device);
        let present = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("present rectangle"),
            size: size_of::<[f32; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (buffers, particles, foliage, water, pipelines) = std::thread::scope(|scope| {
            let buffers = scope.spawn(|| FrameBuffers::new(gpu, layout.clone()));
            let particles = scope.spawn(|| ParticlePass::new(gpu, &layout));
            let foliage = scope.spawn(|| FoliagePass::new(gpu, &layout));
            let water = scope.spawn(|| WaterPass::new(gpu, &layout));
            let pipelines =
                Pipelines::new(&gpu.device, &layout, format, gpu.has_early_depth_test());
            (
                joined(buffers),
                joined(particles),
                joined(foliage),
                joined(water),
                pipelines,
            )
        });
        Self {
            debug: LinePass::new(&gpu.device, &layout, format),
            profile: Timings::new(gpu),
            present,
            clouds_rendered: false,
            fog_rendered: None,
            particles,
            foliage,
            water,
            buffers,
            pipelines,
            cloud_noise: CloudNoise::new(&gpu.device),
            bound_generation: 0,
            targets: None,
            bindings: None,
            history: FrameHistory::default(),
            meter: Meter::Idle,
            submitted: None,
        }
    }

    /// How full the buffer of the grids' voxels was after the last frame
    /// rendered, and the most it may hold on the device.
    pub fn voxel_memory(&self) -> VoxelMemory {
        self.buffers.voxel_memory()
    }

    /// Frames rendered since the history was last reset.
    pub fn frame_index(&self) -> u32 {
        self.history.frame_index
    }

    /// Blocks until the GPU has finished the frame submitted last, and no
    /// longer: the passes a frame being recorded has submitted ahead of the
    /// rest may still be running. Returns at once before the first frame.
    pub fn wait_for_frame(&self, gpu: &Gpu) {
        if let Some(index) = &self.submitted {
            let _ = gpu.device.poll(wgpu::PollType::Wait {
                submission_index: Some(index.clone()),
                timeout: None,
            });
        }
    }

    /// Writes the frame block of `frame` with the exposure the renderer
    /// holds now.
    fn write_frame_block(&self, gpu: &Gpu, frame: &RenderFrame<'_>, profiled: bool) {
        self.buffers.write_uniforms(
            gpu,
            frame,
            &self.history,
            self.particles.volume(),
            UploadOptions {
                particles_enabled: self.particles.draws_scene(),
                profile_rays: profiled,
            },
        );
    }

    /// Forgets every temporal history: the next frame starts accumulation,
    /// anti-aliasing, fog, clouds and exposure afresh, as after a resize.
    pub fn reset_history(&mut self) {
        self.history = FrameHistory::default();
        self.targets = None;
        self.bindings = None;
        self.meter = Meter::Idle;
        self.clouds_rendered = false;
        self.fog_rendered = None;
    }

    /// Creates the images and groups for `extent` when it differs from the
    /// current size, and the groups again when the cloud noise was replaced.
    fn ensure_targets(&mut self, gpu: &Gpu, extent: (u32, u32)) {
        let resized = self
            .targets
            .as_ref()
            .is_none_or(|targets| targets.extent != extent);
        if resized {
            self.targets = Some(Targets::new(&gpu.device, extent));
        }
        let generation = self.cloud_noise.generation;
        if resized || self.bindings.is_none() || self.bound_generation != generation {
            let Some(targets) = self.targets.as_ref() else {
                return;
            };
            let resources = Resources {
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
    /// one frame in flight, as the renderer reads it after the fence of the
    /// frame that measured it.
    fn collect_exposure(&mut self, gpu: &Gpu, frame: &RenderFrame<'_>) {
        let Meter::Pending(ready) = &self.meter else {
            return;
        };
        self.wait_for_frame(gpu);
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
            if std::env::var_os("METER_DEBUG").is_some() {
                eprintln!("meter {average} exposure {}", self.history.auto_exposure);
            }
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
    /// one. A caller that keeps a single frame in flight records the frame
    /// with [`WorldRenderer::record_frame`], waits for the frame before with
    /// [`WorldRenderer::wait_for_frame`] and submits it with
    /// [`WorldRenderer::submit_frame`] instead, so that the recording is
    /// done by the time the GPU is free.
    pub fn render_to(&mut self, gpu: &Gpu, frame: &RenderFrame<'_>, output: Output<'_>) {
        if let Some(recorded) = self.record_frame(gpu, frame, output) {
            self.submit_frame(gpu, frame, recorded);
        }
    }

    /// Uploads `frame` and records every pass of it into `output`, without
    /// waiting for the GPU, so it may run while the frame before is still
    /// being drawn. The passes that read nothing the frame before measures,
    /// from the world volume to the water, are submitted here, with
    /// a frame block that holds the exposure as it stands: the GPU goes on
    /// with them the moment the frame before is done, while the exposure is
    /// read back and the rest is submitted. Only a frame that builds the
    /// images anew, the first one or one of another size, waits first for
    /// the exposure the frame before measured. Returns the recording of the
    /// rest for [`WorldRenderer::submit_frame`], or nothing when there is
    /// nothing to draw into.
    pub fn record_frame(
        &mut self,
        gpu: &Gpu,
        frame: &RenderFrame<'_>,
        output: Output<'_>,
    ) -> Option<RecordedFrame> {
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
        if resized
            || self.bindings.is_none()
            || self.bound_generation != self.cloud_noise.generation
        {
            self.collect_exposure(gpu, frame);
        }
        let offset = advance_cloud_offset(self.history.cloud_offset, frame);
        self.history.cloud_motion = offset - self.history.cloud_offset;
        self.history.cloud_offset = offset;
        self.history.cloud_history_valid =
            environment.clouds.enabled && self.clouds_rendered && !resized;
        let fog = environment.fog.enabled && environment.fog.density > 0.0;
        self.history.fog_history_valid =
            fog && self.fog_rendered == Some(environment.fog.distance) && !resized;
        if resized {
            self.history.frame_index = 0;
        }
        self.ensure_targets(gpu, extent);
        let position = self
            .targets
            .as_ref()
            .map(|targets| targets.position.view.clone())?;
        self.particles
            .prepare(gpu, ParticleBatch::build(frame), &position);
        self.buffers.upload(gpu, frame, self.particles.volume());
        self.foliage
            .prepare(gpu, frame, self.buffers.foliage_grid());
        self.water.prepare(gpu, frame);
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
        let mut early = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("world frame start"),
            });
        let mut zones = match profiled {
            Some(_) => self.profile.begin(gpu, &mut early),
            None => ZoneRecorder::disabled(),
        };
        let recording = Recording {
            frame,
            output: &output,
            rect,
            fog,
            post: PostPlan::of(frame),
            debug,
        };
        self.write_frame_block(gpu, frame, profiled.is_some());
        self.record_start(&mut early, &recording, &mut zones);
        gpu.queue.submit(std::iter::once(early.finish()));
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("world frame"),
            });
        self.record(&mut encoder, &recording, &mut zones);
        Some(RecordedFrame {
            passes: encoder.finish(),
            zones,
            profiled,
            fog,
        })
    }

    /// Submits what [`WorldRenderer::record_frame`] recorded of `frame` and
    /// did not submit itself. What the frame takes from the one before, the
    /// exposure its meter measured, is adopted first, waiting for that
    /// frame's readback when it is still on its way; a caller that keeps a
    /// single frame in flight has waited for that frame by now. The frame
    /// block and the bloom thresholds, which hold the exposure, are written
    /// here, and the exposure meter of this frame is recorded behind its
    /// other passes.
    pub fn submit_frame(&mut self, gpu: &Gpu, frame: &RenderFrame<'_>, recorded: RecordedFrame) {
        let RecordedFrame {
            passes,
            mut zones,
            profiled,
            fog,
        } = recorded;
        let environment = &frame.environment;
        self.collect_exposure(gpu, frame);
        if environment.exposure_mode != ExposureMode::Auto {
            self.history.auto_exposure = 0.0;
        }
        self.write_frame_block(gpu, frame, profiled.is_some());
        self.write_bloom_params(gpu, frame);
        let wants_meter =
            environment.exposure_mode == ExposureMode::Auto && matches!(self.meter, Meter::Idle);
        let tail = (wants_meter || profiled.is_some()).then(|| {
            let mut tail = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("world frame tail"),
                });
            if wants_meter {
                self.record_meter(&mut tail, &mut zones);
            }
            if let Some(frame_number) = profiled {
                self.profile.finish(&mut tail, zones, frame_number);
            }
            tail.finish()
        });
        self.submitted = Some(gpu.queue.submit(std::iter::once(passes).chain(tail)));
        if profiled.is_some() {
            self.profile.submitted();
        }
        if environment.clouds.enabled {
            self.cloud_noise.needs_shapes = false;
            self.cloud_noise.needs_weather = false;
        }
        self.clouds_rendered = environment.clouds.enabled;
        self.fog_rendered = fog.then_some(environment.fog.distance);
        if wants_meter {
            self.request_meter_readback();
        }
        self.history.view_projection = jittered_view_projection(frame, &self.history);
        self.history.jitter = jitter_of(frame, &self.history);
        self.history.camera_position = frame.camera.map_or(Vec3::ZERO, |camera| camera.position);
        self.history.frame_index = self.history.frame_index.wrapping_add(1);
    }

    /// Records the exposure meter over the anti-aliased colour of the frame
    /// being submitted, and the copy of what it measured into the buffer the
    /// next frame reads back.
    fn record_meter(&self, encoder: &mut wgpu::CommandEncoder, zones: &mut ZoneRecorder) {
        let Some(bindings) = self.bindings.as_ref() else {
            return;
        };
        let parity = (self.history.frame_index & 1) as usize;
        zones.zone(encoder, "exposure meter", |encoder, _| {
            self.pipelines.exposure.dispatch_one(
                encoder,
                self.buffers.group(),
                &bindings.exposure[parity],
            );
            encoder.copy_buffer_to_buffer(
                &bindings.meter,
                0,
                &bindings.meter_readback,
                0,
                METER_BYTES,
            );
        });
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
        self.profile.flush(gpu, self.submitted.as_ref());
        self.profile.take()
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

    /// Records the cloud mask, the march of the cells it leaves and the
    /// resolve.
    fn record_clouds(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        bindings: &Bindings,
        parity: usize,
    ) {
        let group = self.buffers.group();
        self.pipelines.cloud_mask.dispatch_groups(
            encoder,
            group,
            &bindings.cloud_mask,
            None,
            (
                targets.cloud_extent.0.div_ceil(CLOUD_TILE),
                targets.cloud_extent.1.div_ceil(CLOUD_TILE),
                1,
            ),
        );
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

    /// Records the fog passes over the half resolution `extent`: tracing the
    /// light the fog scatters, then smoothing it into the history of `parity`.
    fn record_fog(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        zones: &mut ZoneRecorder,
        bindings: &Bindings,
        parity: usize,
        extent: (u32, u32),
    ) {
        let group = self.buffers.group();
        zones.zone(encoder, "fog light", |encoder, _| {
            self.pipelines
                .fog_light
                .dispatch(encoder, group, &bindings.fog_light, None, extent);
        });
        zones.zone(encoder, "fog denoise", |encoder, _| {
            self.pipelines.fog_denoise.dispatch(
                encoder,
                group,
                &bindings.fog_denoise[parity],
                None,
                extent,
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
                ceiling: BLOOM_CEILING / auto_exposure_factor(environment, &self.history),
                padding: 0,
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
            max_radius: if depth_of_field.max_radius.is_finite() {
                depth_of_field.max_radius.clamp(0.0, MAX_BLUR_RADIUS)
            } else {
                0.0
            },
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

    /// Records the passes of a frame that read nothing the frame before
    /// measures and nothing the passes after them write: the world volume,
    /// the sky light, the cloud shadow, the cover map, the primary rays, the
    /// light clusters, the fog, the clouds, the particles and the water.
    fn record_start(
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
        zones.zone(encoder, "sky light", |encoder, _| {
            self.buffers.sky().record(encoder, group);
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
        if recording.fog {
            zones.zone(encoder, "fog", |encoder, zones| {
                self.record_fog(encoder, zones, bindings, parity, visibility);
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
        zones.zone(encoder, "water", |encoder, _| {
            self.water.record(
                encoder,
                group,
                [&targets.water_surface.view, &targets.water_flow.view],
                &targets.depth.view,
            );
        });
    }

    /// Records the passes of a frame that [`WorldRenderer::record_start`]
    /// leaves: the light of the surfaces and everything from the reflections
    /// on, which read the exposure.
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
        zones.zone(encoder, "diffuse light", |encoder, _| {
            pipelines.diffuse_light.dispatch(
                encoder,
                group,
                &bindings.diffuse_light,
                None,
                visibility,
            );
        });
        zones.zone(encoder, "denoise", |encoder, _| {
            pipelines
                .denoise
                .dispatch(encoder, group, &bindings.denoise[parity], None, visibility);
        });
        zones.zone(encoder, "reflections", |encoder, _| {
            pipelines.reflection.dispatch(
                encoder,
                group,
                &bindings.reflection[parity],
                None,
                visibility,
            );
        });
        zones.zone(encoder, "composite hdr", |encoder, _| {
            pipelines
                .composite
                .dispatch(encoder, group, &bindings.composite, None, full);
        });
        zones.zone(encoder, "taa", |encoder, _| {
            pipelines
                .glass_resolve
                .dispatch(encoder, group, &bindings.glass_resolve, None, full);
            pipelines.disocclusion.dispatch(
                encoder,
                group,
                &bindings.disocclusion[parity],
                None,
                full,
            );
            pipelines
                .taa
                .dispatch(encoder, group, &bindings.taa[parity], None, full);
        });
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

    /// Records the raster pass that traces primary rays into the G-buffer and
    /// draws the foliage over what they hit.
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
        if total > 0 {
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
        self.foliage.record(&mut pass, self.buffers.group());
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
        self.pipelines.bloom_streak.dispatch(
            encoder,
            self.buffers.group(),
            &bindings.bloom_streak,
            None,
            targets.bloom_extent(0),
        );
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
