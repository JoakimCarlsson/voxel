//! The per-frame uniform block the world shaders read, and the history the
//! temporal passes carry from one frame to the next.
//!
//! The values follow the renderer's `make_frame_uniforms`, in its
//! operation order. The block itself is laid out for wgpu: it keeps every field
//! of `FrameUniforms` and adds the offsets of the buffers this port
//! shares between several tables. The matrices are the Vulkan-style matrices with
//! their Y row negated, which is the only difference between the two clip
//! spaces; depth stays reversed, near at one and far at zero.

use voxel_math::{Vec3, select_clamp, select_max};

use crate::atmosphere::{AtmosphereParameters, SkyLight};
use crate::frame::{
    AmbientSource, AutoExposure, Environment, ExposureMode, Extent, LightKind, Mat4, RenderFrame,
    SkyModel, VOXEL_SIZE_METERS, Vec2,
};
use crate::world::ParticleVolume;
use crate::{clouds, weather};

/// Most directional lights the sky model considers.
pub const MAX_SKY_LIGHTS: usize = 4;

/// Frames of history a temporally accumulated value keeps at most. Short, so
/// that a shadow that moves is followed within a few frames; the spatial
/// filter after it does most of the smoothing.
pub const DEFAULT_HISTORY_LIMIT: u32 = 8;

/// Ambient occlusion rays per half resolution pixel.
const AMBIENT_OCCLUSION_RAYS: u32 = 2;

/// Number of Halton samples the projection jitter cycles through.
const JITTER_SAMPLES: u32 = 8;

/// State the renderer carries between frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameHistory {
    /// The previous frame's jittered world to clip matrix, in the Vulkan
    /// convention.
    pub view_projection: Mat4,
    /// The previous frame's camera position.
    pub camera_position: Vec3,
    /// The previous frame's projection jitter in the Vulkan clip units.
    pub jitter: Vec2,
    /// How many frames have been rendered since the history was reset.
    pub frame_index: u32,
    /// Frames of history temporal accumulation keeps at most.
    pub history_limit: u32,
    /// The adapted exposure multiplier, or zero before one exists.
    pub auto_exposure: f32,
    /// How far the clouds have drifted with the wind.
    pub cloud_offset: Vec3,
    /// How far the clouds moved over the last frame.
    pub cloud_motion: Vec3,
    /// Whether the cloud history holds a frame to reproject.
    pub cloud_history_valid: bool,
    /// Whether the fog volume holds a frame to reproject.
    pub fog_history_valid: bool,
}

impl Default for FrameHistory {
    /// Returns the history before the first frame.
    fn default() -> Self {
        Self {
            view_projection: Mat4::IDENTITY,
            camera_position: Vec3::ZERO,
            jitter: Vec2::default(),
            frame_index: 0,
            history_limit: DEFAULT_HISTORY_LIMIT,
            auto_exposure: 0.0,
            cloud_offset: Vec3::ZERO,
            cloud_motion: Vec3::ZERO,
            cloud_history_valid: false,
            fog_history_valid: false,
        }
    }
}

/// Sizes and offsets of the grid buffers a frame uploaded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GridCounts {
    /// Grids in the grid table.
    pub grids: u32,
    /// Grids in the cell index that shadow rays walk.
    pub indexed: u32,
    /// Word offset of that index in the index buffer.
    pub index_base: u32,
    /// Word offset of the smoke densities in the same buffer.
    pub density_base: u32,
    /// The world volume.
    pub world: WorldState,
    /// The sky light volume.
    pub sky: SkyState,
    /// Light cluster tiles across the target.
    pub tile_count_x: u32,
    /// Words of light bits in each tile.
    pub light_words: u32,
}

/// What the shaders are told of the world volume.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldState {
    /// Whether rays trace the world at all.
    pub enabled: bool,
    /// Whether the volume is built; false when it does not fit the device.
    pub active: bool,
    /// World position of the volume's corner.
    pub origin: [f32; 3],
    /// Size in cells; zero when the volume is not built.
    pub dims: [u32; 3],
    /// Word offset of each occupancy level in the volume's buffer.
    pub offsets: [u32; 4],
}

/// What the shaders are told of the sky light volume.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkyState {
    /// Cascades in use; zero when ambient light is not occluded.
    pub cascades: u32,
    /// Edge of a cell of the finest cascade in metres.
    pub cell: f32,
    /// The lowest world cell of each cascade.
    pub bases: [[i32; 3]; 3],
}

/// The block the shaders read as `FrameUniforms`, field for field.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FrameUniforms {
    /// World to clip matrix of the jittered camera.
    pub view_projection: [[f32; 4]; 4],
    /// The previous frame's matrix.
    pub prev_view_projection: [[f32; 4]; 4],
    /// Camera position.
    pub camera_position: [f32; 3],
    /// Near plane distance.
    pub z_near: f32,
    /// Camera right axis.
    pub camera_right: [f32; 3],
    /// Half the width of the near plane.
    pub near_half_width: f32,
    /// Camera up axis.
    pub camera_up: [f32; 3],
    /// Half the height of the near plane.
    pub near_half_height: f32,
    /// Camera forward axis.
    pub camera_forward: [f32; 3],
    /// One for an orthographic camera.
    pub orthographic: u32,
    /// The previous frame's camera position.
    pub prev_camera_position: [f32; 3],
    /// Frames rendered so far.
    pub frame_index: u32,
    /// Ambient radiance.
    pub ambient: [f32; 3],
    /// Lights in the light buffer.
    pub light_count: u32,
    /// Gradient sky colour at the zenith.
    pub sky_top: [f32; 3],
    /// Sky brightness.
    pub sky_energy: f32,
    /// Gradient sky colour at the horizon.
    pub sky_horizon: [f32; 3],
    /// Exposure multiplier.
    pub exposure: f32,
    /// Gradient sky colour below the horizon.
    pub sky_ground: [f32; 3],
    /// Tone curve, one for ACES.
    pub tonemapper: u32,
    /// Target size in pixels.
    pub extent: [u32; 2],
    /// Grids in the grid table.
    pub grid_count: u32,
    /// Frames of visibility history kept.
    pub history_limit: u32,
    /// Edge length of a voxel in metres.
    pub voxel_size: f32,
    /// Ambient occlusion reach in metres.
    pub ao_distance: f32,
    /// Ambient occlusion rays per pixel.
    pub ao_rays: u32,
    /// One when the sky fills the background.
    pub background_mode: u32,
    /// The flat background colour.
    pub background_color: [f32; 3],
    /// Ambient occlusion strength.
    pub ao_intensity: f32,
    /// Origin of the world volume.
    pub world_origin: [f32; 3],
    /// Word offset of the shadow cell index.
    pub fallback_base: u32,
    /// Size of the world volume in cells; zero when it is not in use.
    pub world_dims: [u32; 3],
    /// Word offset of the smoke densities in the auxiliary buffer.
    pub density_base: u32,
    /// Light cluster tiles across the target.
    pub tile_count_x: u32,
    /// Padding.
    pub tile_pad: u32,
    /// Padding.
    pub index_pad: u32,
    /// Grids in the shadow cell index.
    pub fallback_grid_count: u32,
    /// Origin of the particle density volume.
    pub volume_origin: [f32; 3],
    /// Edge length of a density cell.
    pub volume_cell: f32,
    /// Size of the particle density volume in cells.
    pub volume_dims: [u32; 3],
    /// One when smoke shades the world.
    pub volume_shadows: u32,
    /// Fog colour.
    pub fog_color: [f32; 3],
    /// Fog density at its reference height.
    pub fog_density: f32,
    /// Fog reference height.
    pub fog_height: f32,
    /// How fast fog thins with height.
    pub fog_falloff: f32,
    /// Fog phase anisotropy.
    pub fog_anisotropy: f32,
    /// How far fog is marched.
    pub fog_distance: f32,
    /// Ambient light scattered by fog.
    pub fog_ambient: f32,
    /// One when fog is drawn.
    pub fog_enabled: u32,
    /// Projection jitter in the Vulkan clip units.
    pub jitter: [f32; 2],
    /// Shadow softness.
    pub shadow_softness: f32,
    /// History share temporal anti-aliasing keeps.
    pub taa_history_weight: f32,
    /// One when temporal anti-aliasing is on.
    pub taa_enabled: u32,
    /// One when the particle image holds particles.
    pub particles_enabled: u32,
    /// One when bloom is on.
    pub bloom_enabled: u32,
    /// Brightness where bloom starts.
    pub bloom_threshold: f32,
    /// Bloom strength.
    pub bloom_intensity: f32,
    /// The power the tone mapped colour is raised to: one over the gamma scale.
    pub gamma_power: f32,
    /// One for the physical sky.
    pub sky_model: u32,
    /// Sky haze.
    pub sky_haze: f32,
    /// Star brightness.
    pub star_energy: f32,
    /// Sky lights in the arrays below.
    pub sky_light_count: u32,
    /// Cosine of the star rotation.
    pub star_rotation_cos: f32,
    /// Sine of the star rotation.
    pub star_rotation_sin: f32,
    /// Altitude of the viewer in kilometres.
    pub sky_altitude: f32,
    /// Padding.
    pub sky_pad: u32,
    /// Direction toward each sky light, with its angular radius in `w`.
    pub sky_light_direction: [[f32; 4]; MAX_SKY_LIGHTS],
    /// Radiance of each sky light.
    pub sky_light_radiance: [[f32; 4]; MAX_SKY_LIGHTS],
    /// The axis the stars turn about.
    pub star_axis: [f32; 3],
    /// Padding.
    pub star_pad: u32,
    /// One when clouds are drawn.
    pub clouds_enabled: u32,
    /// Cloud coverage.
    pub cloud_coverage: f32,
    /// Cloud density.
    pub cloud_density: f32,
    /// Cloud type.
    pub cloud_type: f32,
    /// Cloud base height in kilometres.
    pub cloud_bottom: f32,
    /// Cloud layer thickness in kilometres.
    pub cloud_thickness: f32,
    /// Cloud erosion.
    pub cloud_erosion: f32,
    /// Cloud shadow strength.
    pub cloud_shadow_strength: f32,
    /// How far the wind has moved the clouds.
    pub cloud_offset: [f32; 3],
    /// Side of the cloud shadow map in metres.
    pub cloud_shadow_extent: f32,
    /// Ground corner of the cloud shadow map.
    pub cloud_shadow_origin: [f32; 2],
    /// One when the cloud history can be reprojected.
    pub cloud_history_valid: u32,
    /// One when a light casts cloud shadows.
    pub cloud_shadow_enabled: u32,
    /// Direction toward the light that casts cloud shadows.
    pub cloud_shadow_direction: [f32; 3],
    /// Padding.
    pub cloud_pad: u32,
    /// How far the clouds moved over the last frame.
    pub cloud_motion: [f32; 3],
    /// Padding.
    pub cloud_motion_pad: u32,
    /// Rayleigh scattering per kilometre.
    pub atmosphere_rayleigh: [f32; 3],
    /// Rayleigh scale height.
    pub atmosphere_rayleigh_height: f32,
    /// Ozone absorption per kilometre.
    pub atmosphere_ozone: [f32; 3],
    /// Mie scattering per kilometre, with haze applied.
    pub atmosphere_mie_scattering: f32,
    /// Planet radius in kilometres.
    pub atmosphere_ground: f32,
    /// Radius of the top of the atmosphere in kilometres.
    pub atmosphere_top: f32,
    /// Mie scale height.
    pub atmosphere_mie_height: f32,
    /// Mie extinction per kilometre, with haze applied.
    pub atmosphere_mie_extinction: f32,
    /// Mie phase anisotropy.
    pub atmosphere_mie_g: f32,
    /// Size of the cloud shapes in metres.
    pub cloud_shape_scale: f32,
    /// Size of the cloud detail in metres.
    pub cloud_detail_scale: f32,
    /// Size of the weather pattern in metres.
    pub cloud_weather_scale: f32,
    /// Cloud extinction scale.
    pub cloud_extinction_scale: f32,
    /// Forward scattering anisotropy of clouds.
    pub cloud_forward_g: f32,
    /// Back scattering anisotropy of clouds.
    pub cloud_back_g: f32,
    /// Share of back scattering.
    pub cloud_back_weight: f32,
    /// Cloud sun light scale.
    pub cloud_sun_scale: f32,
    /// Cloud ambient light scale.
    pub cloud_ambient_scale: f32,
    /// Padding.
    pub cloud_look_pad: [u32; 2],
    /// Wind velocity.
    pub weather_wind: [f32; 3],
    /// Surface wetness.
    pub wetness: f32,
    /// Snow colour.
    pub snow_color: [f32; 3],
    /// Puddle amount.
    pub puddles: f32,
    /// Snow amount.
    pub snow_amount: f32,
    /// Wetness under cover.
    pub covered_wetness: f32,
    /// Side of the cover map in metres.
    pub cover_extent: f32,
    /// Lowest height of the cover map.
    pub cover_base: f32,
    /// Ground corner of the cover map.
    pub cover_origin: [f32; 2],
    /// Height range of the cover map.
    pub cover_range: f32,
    /// Weather pass flags.
    pub weather_flags: u32,
    /// Light the lightning adds.
    pub lightning_radiance: [f32; 3],
    /// Highest point of the scene.
    pub cover_ceiling: f32,
    /// Word offset of each occupancy level of the world volume; the ids start at zero.
    pub world_offsets: [u32; 4],
    /// One when shadow, occlusion and reflection rays trace the world.
    pub world_enabled: u32,
    /// One when the visibility pass counts its rays.
    pub profile_rays: u32,
    /// Words of light bits each tile of the light clusters holds.
    pub light_words: u32,
    /// Padding.
    pub cluster_pad: u32,
    /// The previous frame's projection jitter in the Vulkan clip units.
    pub prev_jitter: [f32; 2],
    /// One when the fog volume history can be reprojected.
    pub fog_history_valid: u32,
    /// Padding.
    pub fog_pad: u32,
    /// What a metre of water takes out of the light passing through it.
    pub water_absorption: [f32; 3],
    /// Scale of the ripples on water.
    pub water_ripples: f32,
    /// The colour deep water scatters back.
    pub water_scatter: [f32; 3],
    /// Scale of the foam on water.
    pub water_foam: f32,
    /// The lowest world cell of each cascade of the sky light volume.
    pub sky_base: [[i32; 4]; 3],
    /// Edge of a cell of the finest cascade of the sky light volume in metres.
    pub sky_cell: f32,
    /// Cascades of the sky light volume; zero when ambient light is not occluded.
    pub sky_cascades: u32,
    /// Padding.
    pub sky_light_pad: [u32; 2],
    /// The colour the exposed image is multiplied by.
    pub color_balance: [f32; 3],
    /// How much of its colour the exposed image keeps.
    pub saturation: f32,
}

const _: () = assert!(size_of::<FrameUniforms>() == 1088);

/// The value of the Halton sequence at `index` in `base`.
fn halton(mut index: u32, base: u32) -> f32 {
    let mut result = 0.0;
    let mut scale = 1.0;
    while index > 0 {
        scale /= base as f32;
        result += scale * (index % base) as f32;
        index /= base;
    }
    result
}

/// The sub-pixel jitter in clip units for a frame, cycling through eight
/// Halton samples; zero for an empty extent.
fn frame_jitter(frame_index: u32, extent: Extent) -> Vec2 {
    if extent.width == 0 || extent.height == 0 {
        return Vec2::default();
    }
    let sample = frame_index % JITTER_SAMPLES + 1;
    Vec2::new(
        (halton(sample, 2) - 0.5) * 2.0 / extent.width as f32,
        (halton(sample, 3) - 0.5) * 2.0 / extent.height as f32,
    )
}

/// The jitter of a frame: zero without a camera or temporal anti-aliasing.
pub fn jitter_of(frame: &RenderFrame<'_>, history: &FrameHistory) -> Vec2 {
    if frame.camera.is_some() && frame.environment.taa_enabled {
        frame_jitter(history.frame_index, frame.extent)
    } else {
        Vec2::default()
    }
}

/// A projection offset by `jitter` in clip space.
fn jitter_projection(mut projection: Mat4, jitter: Vec2) -> Mat4 {
    for column in 0..4 {
        projection.m[column * 4] += jitter.x * projection.m[column * 4 + 3];
        projection.m[column * 4 + 1] += jitter.y * projection.m[column * 4 + 3];
    }
    projection
}

/// The camera's world to clip matrix with the frame's jitter applied, in the
/// Vulkan convention; identity without a camera.
pub fn jittered_view_projection(frame: &RenderFrame<'_>, history: &FrameHistory) -> Mat4 {
    match &frame.camera {
        Some(camera) => jitter_projection(camera.view_projection, jitter_of(frame, history)),
        None => Mat4::IDENTITY,
    }
}

/// The directional lights that are part of the sky, at most [`MAX_SKY_LIGHTS`].
pub fn sky_lights_of(frame: &RenderFrame<'_>) -> Vec<SkyLight> {
    frame
        .lights
        .iter()
        .filter(|light| light.kind == LightKind::Directional && light.in_sky)
        .take(MAX_SKY_LIGHTS)
        .map(SkyLight::of)
        .collect()
}

/// The average radiance of the gradient sky, weighting the horizon double.
pub fn sky_ambient(environment: &Environment<'_>) -> Vec3 {
    let sum = environment.sky_top.to_vec3()
        + environment.sky_horizon.to_vec3() * 2.0
        + environment.sky_ground.to_vec3();
    sum * (0.25 * environment.sky_energy)
}

/// The ambient radiance of a frame: the flat colour or the sky, dimmed by
/// cloud cover.
pub fn ambient_radiance(frame: &RenderFrame<'_>) -> Vec3 {
    let environment = &frame.environment;
    if environment.ambient_source == AmbientSource::Color {
        return environment.ambient.to_vec3() * environment.ambient_energy;
    }
    let clouded = if environment.clouds.enabled {
        1.0 - environment.clouds.ambient_dimming * environment.clouds.coverage
    } else {
        1.0
    };
    if environment.sky_model == SkyModel::Physical {
        return AtmosphereParameters::of_frame(frame).ambient(&sky_lights_of(frame))
            * (environment.sky_energy * environment.ambient_energy * clouded);
    }
    sky_ambient(environment) * (environment.ambient_energy * clouded)
}

/// The exposure multiplier auto exposure has adapted to, or one.
pub fn auto_exposure_factor(environment: &Environment<'_>, history: &FrameHistory) -> f32 {
    if environment.exposure_mode == ExposureMode::Auto && history.auto_exposure > 0.0 {
        history.auto_exposure
    } else {
        1.0
    }
}

/// Moves auto exposure toward the exposure that brings the metered
/// `brightness` of the image to the key, within the limits, by the share of
/// the way the speed gives for `delta_seconds`; snaps to it when none exists
/// yet.
pub fn adapt_exposure(
    current: f32,
    brightness: f32,
    delta_seconds: f32,
    settings: &AutoExposure,
) -> f32 {
    let target = select_clamp(
        settings.key / select_max(brightness, 1e-6),
        settings.minimum,
        settings.maximum,
    );
    if current <= 0.0 {
        return target;
    }
    let blend = 1.0 - (-settings.speed * select_max(delta_seconds, 0.0)).exp();
    lerp(current, target, blend)
}

/// `std::lerp` for finite values: exact at both ends and monotonic between.
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    if (a <= 0.0 && b >= 0.0) || (a >= 0.0 && b <= 0.0) {
        return t * b + (1.0 - t) * a;
    }
    if t == 1.0 {
        return b;
    }
    let x = a + t * (b - a);
    if (t > 1.0) == (b > a) {
        if b > x { b } else { x }
    } else if x > b {
        b
    } else {
        x
    }
}

impl FrameUniforms {
    /// Builds the block for a frame, its history and the buffers uploaded for it.
    pub fn new(
        frame: &RenderFrame<'_>,
        history: &FrameHistory,
        counts: GridCounts,
        volume: &ParticleVolume,
        particles_enabled: bool,
        profile_rays: bool,
    ) -> Self {
        let environment = &frame.environment;
        let mut uniforms = <Self as bytemuck::Zeroable>::zeroed();
        uniforms.view_projection = jittered_view_projection(frame, history)
            .flip_clip_y()
            .to_cols_array_2d();
        uniforms.prev_view_projection = history.view_projection.flip_clip_y().to_cols_array_2d();
        if let Some(camera) = &frame.camera {
            uniforms.jitter = jitter_of(frame, history).to_array();
            uniforms.camera_position = camera.position.to_array();
            uniforms.z_near = camera.z_near;
            uniforms.camera_right = camera.right.to_array();
            uniforms.near_half_width = camera.near_half_extents.x;
            uniforms.camera_up = camera.up.to_array();
            uniforms.near_half_height = camera.near_half_extents.y;
            uniforms.camera_forward = camera.forward.to_array();
            uniforms.orthographic = u32::from(camera.orthographic);
        }
        uniforms.prev_camera_position = history.camera_position.to_array();
        uniforms.prev_jitter = history.jitter.to_array();
        uniforms.fog_history_valid = u32::from(history.fog_history_valid);
        uniforms.frame_index = history.frame_index;
        let water = &frame.water_settings;
        uniforms.water_absorption = [water.absorption.r, water.absorption.g, water.absorption.b];
        uniforms.water_ripples = water.ripples;
        uniforms.water_scatter = [water.scatter.r, water.scatter.g, water.scatter.b];
        uniforms.water_foam = water.foam;

        let lightning = &frame.weather.lightning;
        uniforms.ambient =
            (ambient_radiance(frame) + lightning.color.to_vec3() * lightning.flash).to_array();
        let exposure_factor = auto_exposure_factor(environment, history);
        uniforms.light_count = frame.lights.len() as u32;
        uniforms.sky_top = environment.sky_top.to_vec3().to_array();
        uniforms.sky_energy = environment.sky_energy;
        uniforms.sky_horizon = environment.sky_horizon.to_vec3().to_array();
        uniforms.exposure = environment.exposure * exposure_factor;
        uniforms.sky_ground = environment.sky_ground.to_vec3().to_array();
        uniforms.tonemapper = environment.tonemapper as u32;
        uniforms.saturation = environment.saturation;
        uniforms.color_balance = environment.color_balance.to_vec3().to_array();
        uniforms.gamma_power = 1.0 / select_max(environment.gamma, 0.1);
        uniforms.extent = [frame.extent.width, frame.extent.height];
        uniforms.grid_count = counts.grids;
        uniforms.history_limit = history.history_limit;
        uniforms.voxel_size = VOXEL_SIZE_METERS;
        uniforms.ao_distance = environment.ao_distance;
        uniforms.ao_rays = if environment.ao_enabled {
            AMBIENT_OCCLUSION_RAYS
        } else {
            0
        };
        uniforms.background_mode = environment.background_mode as u32;
        uniforms.background_color = environment.background.to_vec3().to_array();
        uniforms.ao_intensity = environment.ao_intensity;
        uniforms.shadow_softness = if environment.soft_shadows_enabled {
            environment.shadow_softness
        } else {
            0.0
        };
        uniforms.taa_enabled = u32::from(environment.taa_enabled);
        uniforms.taa_history_weight = environment.taa_history_weight;
        uniforms.bloom_enabled = u32::from(environment.bloom_enabled);
        uniforms.bloom_threshold = environment.bloom_threshold / exposure_factor;
        uniforms.bloom_intensity = environment.bloom_intensity;
        uniforms.world_enabled = u32::from(counts.world.enabled);
        uniforms.world_origin = counts.world.origin;
        uniforms.world_dims = counts.world.dims;
        uniforms.world_offsets = counts.world.offsets;
        uniforms.light_words = counts.light_words;
        uniforms.sky_base = counts.sky.bases.map(|base| [base[0], base[1], base[2], 0]);
        uniforms.sky_cell = counts.sky.cell;
        uniforms.sky_cascades = counts.sky.cascades;
        uniforms.tile_count_x = counts.tile_count_x;
        uniforms.write_fog(environment);
        uniforms.write_sky(frame);
        clouds::write(&mut uniforms, frame, history);
        weather::write(&mut uniforms, frame);
        uniforms.fallback_base = counts.index_base;
        uniforms.fallback_grid_count = counts.indexed;
        uniforms.density_base = counts.density_base;
        uniforms.particles_enabled = u32::from(particles_enabled);
        uniforms.profile_rays = u32::from(profile_rays);
        uniforms.volume_origin = volume.origin.to_array();
        uniforms.volume_cell = volume.cell_size;
        uniforms.volume_dims = if volume.density.is_empty() {
            [0; 3]
        } else {
            volume.dims
        };
        uniforms.volume_shadows = u32::from(volume.casts_shadows);
        uniforms
    }

    /// Writes the fog fields.
    fn write_fog(&mut self, environment: &Environment<'_>) {
        let fog = &environment.fog;
        self.fog_color = fog.color.to_vec3().to_array();
        self.fog_density = fog.density;
        self.fog_height = fog.height;
        self.fog_falloff = fog.falloff;
        self.fog_anisotropy = fog.anisotropy;
        self.fog_distance = fog.distance;
        self.fog_ambient = fog.ambient;
        self.fog_enabled = u32::from(fog.enabled && fog.density > 0.0);
    }

    /// Writes the sky, star and atmosphere fields and the sky light arrays.
    fn write_sky(&mut self, frame: &RenderFrame<'_>) {
        let environment = &frame.environment;
        self.sky_model = environment.sky_model as u32;
        self.sky_haze = environment.sky_haze;
        self.star_energy = environment.star_energy;
        self.star_axis = environment.star_axis.to_array();
        self.star_rotation_cos = environment.star_rotation.to_radians().cos();
        self.star_rotation_sin = environment.star_rotation.to_radians().sin();
        let atmosphere = AtmosphereParameters::of_frame(frame);
        self.sky_altitude = atmosphere.altitude_km;
        self.atmosphere_rayleigh = atmosphere.rayleigh.to_array();
        self.atmosphere_rayleigh_height = atmosphere.rayleigh_height_km;
        self.atmosphere_ozone = atmosphere.ozone.to_array();
        self.atmosphere_mie_scattering = atmosphere.mie_scattering * atmosphere.haze;
        self.atmosphere_ground = atmosphere.ground_km;
        self.atmosphere_top = atmosphere.top_km;
        self.atmosphere_mie_height = atmosphere.mie_height_km;
        self.atmosphere_mie_extinction = atmosphere.mie_extinction * atmosphere.haze;
        self.atmosphere_mie_g = atmosphere.mie_g;
        let sky_lights = sky_lights_of(frame);
        self.sky_light_count = sky_lights.len() as u32;
        for (index, light) in sky_lights.iter().enumerate() {
            let direction = light.direction;
            self.sky_light_direction[index] =
                [direction.x, direction.y, direction.z, light.angular_radius];
            let radiance = light.radiance;
            self.sky_light_radiance[index] = [radiance.x, radiance.y, radiance.z, 0.0];
        }
    }
}
