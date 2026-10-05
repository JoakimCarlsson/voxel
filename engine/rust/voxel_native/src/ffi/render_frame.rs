//! The render frame wire types and their conversion.
//!
//! [`RenderFrameC`] is the C++ `RenderFrame` as `engine/renderer/render_frame_bridge.hpp`
//! lays it out: flags as 32-bit integers, enumerations as their 32-bit
//! discriminants and every array as a pointer and a count into memory C++
//! owns. [`frame_from_wire`] turns it into a [`RenderFrame`] that borrows the
//! voxels, palettes and particles in place and copies the small arrays; it
//! rejects an unknown discriminant or an array whose length disagrees with the
//! grid's size instead of guessing.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use voxel_math::{Transform, Vec3};
use voxel_render::frame::{
    AmbientSource, Atmosphere, AutoExposure, BackgroundMode, Camera, Clouds, Color, Environment,
    ExposureMode, Extent, FieldSettings, FieldState, Fog, Grid, GridDims, GridHandle, Light,
    LightKind, Lightning, Mat4, Material, PALETTE_SIZE, PARTICLE_FIELD_RAMP_SAMPLES,
    PARTICLE_IMPACT_SAMPLES, Particle, ParticleBillboard, ParticleBlend, ParticleField,
    ParticleFieldCover, ParticleImpact, ParticleLayer, ParticleShading, ParticleSprite,
    ParticleStyle, RenderFrame, SkyModel, SurfaceWeather, Tonemapper, Vec2, Weather, WeatherMap,
    WorldVolume, WorldVolumeDims,
};

/// Bit of [`LightC::flags`]: the light casts shadows.
const LIGHT_SHADOW: u32 = 1;

/// Bit of [`LightC::flags`]: the light may cast cloud shadows.
const LIGHT_CASTS_CLOUD_SHADOW: u32 = 1 << 1;

/// Bit of [`LightC::flags`]: the light is the one that casts the cloud shadow.
const LIGHT_CLOUD_SHADOW: u32 = 1 << 2;

/// Bit of [`LightC::flags`]: the light shines on the scene.
const LIGHT_LIGHTS_SCENE: u32 = 1 << 3;

/// Bit of [`LightC::flags`]: the light draws a disc in the sky.
const LIGHT_IN_SKY: u32 = 1 << 4;

/// Bit of [`ParticleStyleC::flags`]: a volume shadows itself.
const STYLE_SELF_SHADOW: u32 = 1;

/// Bit of [`ParticleStyleC::flags`]: the world shadows the particles.
const STYLE_RECEIVE_SHADOWS: u32 = 1 << 1;

/// Bit of [`ParticleStyleC::flags`]: the particles shadow the world.
const STYLE_CAST_SHADOWS: u32 = 1 << 2;

/// The frame was read.
const STATUS_OK: i32 = 0;

/// A pointer was null where a count asked for elements, or the frame pointer
/// itself was null: `std::invalid_argument`.
const STATUS_NULL: i32 = 0x0201;

/// An enumeration held an unknown discriminant: `std::invalid_argument`.
const STATUS_ENUM: i32 = 0x0202;

/// A grid's voxel or palette count disagrees with its size:
/// `std::invalid_argument`.
const STATUS_GRID: i32 = 0x0203;

/// The call panicked.
const STATUS_PANIC: i32 = 0xFF00;

/// Why a wire frame could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireError {
    /// A pointer was null where its count asked for elements.
    Null,
    /// An enumeration held an unknown discriminant.
    Enum,
    /// A grid's voxel or palette count disagrees with its size.
    Grid,
}

impl WireError {
    /// The status the calls return for the error.
    pub fn status(self) -> i32 {
        match self {
            Self::Null => STATUS_NULL,
            Self::Enum => STATUS_ENUM,
            Self::Grid => STATUS_GRID,
        }
    }
}

/// Mirrors `RenderBridgeCamera`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CameraC {
    /// World position of the view.
    pub position: Vec3,
    /// Unit vector to the right.
    pub right: Vec3,
    /// Unit vector up.
    pub up: Vec3,
    /// Unit vector forward.
    pub forward: Vec3,
    /// Half the near plane's width and height.
    pub near_half_extents: Vec2,
    /// Near plane distance.
    pub z_near: f32,
    /// World to clip matrix in the Vulkan convention.
    pub view_projection: Mat4,
    /// One for an orthographic projection.
    pub orthographic: u32,
}

/// Mirrors `RenderBridgeLight`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LightC {
    /// [`LightKind`] discriminant.
    pub kind: u32,
    /// World position.
    pub position: Vec3,
    /// Unit direction the light faces.
    pub direction: Vec3,
    /// Colour.
    pub color: Color,
    /// Energy.
    pub energy: f32,
    /// Reach in metres.
    pub range: f32,
    /// Cone angle in degrees.
    pub spot_angle_degrees: f32,
    /// Softness of the cone edge.
    pub spot_angle_blend: f32,
    /// Emitter radius.
    pub source_radius: f32,
    /// Share of the light through the atmosphere.
    pub transmittance: Vec3,
    /// The `LIGHT_*` bits.
    pub flags: u32,
}

/// Mirrors `RenderBridgeFog`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FogC {
    /// One when fog is drawn.
    pub enabled: u32,
    /// Scattering colour.
    pub color: Color,
    /// Extinction at the reference height.
    pub density: f32,
    /// Reference height.
    pub height: f32,
    /// Falloff above the height.
    pub falloff: f32,
    /// Phase anisotropy.
    pub anisotropy: f32,
    /// March distance.
    pub distance: f32,
    /// Ambient share.
    pub ambient: f32,
}

/// Mirrors `RenderBridgeClouds`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CloudsC {
    /// One when clouds are drawn.
    pub enabled: u32,
    /// Coverage.
    pub coverage: f32,
    /// Density scale.
    pub density: f32,
    /// Cloud type.
    pub cloud_type: f32,
    /// Base of the layer in metres.
    pub bottom: f32,
    /// Thickness in metres.
    pub thickness: f32,
    /// Detail erosion.
    pub erosion: f32,
    /// Wind velocity.
    pub wind: Vec3,
    /// Shadow strength.
    pub shadow: f32,
    /// Shape noise size.
    pub shape_scale: f32,
    /// Detail noise size.
    pub detail_scale: f32,
    /// Weather map size.
    pub weather_scale: f32,
    /// Extinction scale.
    pub extinction: f32,
    /// Forward lobe anisotropy.
    pub forward_scattering: f32,
    /// Back lobe anisotropy.
    pub back_scattering: f32,
    /// Back lobe weight.
    pub back_weight: f32,
    /// Sun term scale.
    pub sun_scale: f32,
    /// Ambient term scale.
    pub ambient_scale: f32,
    /// Ambient dimming by coverage.
    pub ambient_dimming: f32,
    /// Side of the shadow map in metres.
    pub shadow_extent: f32,
}

/// Mirrors the C++ `AutoExposure`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AutoExposureC {
    /// Lowest multiplier.
    pub minimum: f32,
    /// Highest multiplier.
    pub maximum: f32,
    /// Adaptation rate.
    pub speed: f32,
    /// Key luminance.
    pub key: f32,
}

/// Mirrors the C++ `Atmosphere`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AtmosphereC {
    /// Planet radius in metres.
    pub planet_radius: f32,
    /// Atmosphere depth in metres.
    pub height: f32,
    /// Rayleigh tint.
    pub rayleigh: Color,
    /// Rayleigh scale height.
    pub rayleigh_height: f32,
    /// Mie scale height.
    pub mie_height: f32,
    /// Mie anisotropy.
    pub mie_anisotropy: f32,
    /// Ozone scale.
    pub ozone: f32,
}

/// Mirrors `RenderBridgeEnvironment`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EnvironmentC {
    /// [`BackgroundMode`] discriminant.
    pub background_mode: u32,
    /// Flat background colour.
    pub background: Color,
    /// Flat ambient colour.
    pub ambient: Color,
    /// Ambient brightness.
    pub ambient_energy: f32,
    /// [`AmbientSource`] discriminant.
    pub ambient_source: u32,
    /// [`SkyModel`] discriminant.
    pub sky_model: u32,
    /// Gradient zenith colour.
    pub sky_top: Color,
    /// Gradient horizon colour.
    pub sky_horizon: Color,
    /// Gradient ground colour.
    pub sky_ground: Color,
    /// Sky brightness.
    pub sky_energy: f32,
    /// Physical sky haze.
    pub sky_haze: f32,
    /// Star brightness.
    pub star_energy: f32,
    /// Star rotation axis.
    pub star_axis: Vec3,
    /// Star rotation in degrees.
    pub star_rotation: f32,
    /// One when ambient occlusion is traced.
    pub ao_enabled: u32,
    /// Ambient occlusion reach.
    pub ao_distance: f32,
    /// Ambient occlusion strength.
    pub ao_intensity: f32,
    /// One when shadows are soft.
    pub soft_shadows_enabled: u32,
    /// Shadow softness.
    pub shadow_softness: f32,
    /// One when temporal anti-aliasing runs.
    pub taa_enabled: u32,
    /// History weight of temporal anti-aliasing.
    pub taa_history_weight: f32,
    /// One when bloom runs.
    pub bloom_enabled: u32,
    /// Bloom threshold.
    pub bloom_threshold: f32,
    /// Bloom strength.
    pub bloom_intensity: f32,
    /// Exposure multiplier.
    pub exposure: f32,
    /// [`ExposureMode`] discriminant.
    pub exposure_mode: u32,
    /// Automatic exposure limits.
    pub auto_exposure: AutoExposureC,
    /// [`Tonemapper`] discriminant.
    pub tonemapper: u32,
    /// Fog.
    pub fog: FogC,
    /// Clouds.
    pub clouds: CloudsC,
    /// Atmosphere.
    pub atmosphere: AtmosphereC,
    /// Weather map width in pixels.
    pub weather_map_width: u32,
    /// Weather map height in pixels.
    pub weather_map_height: u32,
    /// Weather map pixels, RGBA8; null without a map.
    pub weather_map_pixels: *const u8,
    /// Bytes at `weather_map_pixels`.
    pub weather_map_byte_count: usize,
    /// What names the map; zero without one.
    pub weather_map_key: u64,
}

/// Mirrors `RenderBridgeWeather`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WeatherC {
    /// Wind velocity.
    pub wind: Vec3,
    /// Wetness.
    pub wetness: f32,
    /// Puddles.
    pub puddles: f32,
    /// Snow.
    pub snow: f32,
    /// Wetness under cover.
    pub covered_wetness: f32,
    /// Snow colour.
    pub snow_color: Color,
    /// Lightning brightness.
    pub flash: f32,
    /// Lightning colour.
    pub lightning_color: Color,
    /// Cover map side in metres.
    pub cover_extent: f32,
}

/// Mirrors `RenderBridgeGrid`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GridC {
    /// Handle slot.
    pub handle_index: u32,
    /// Handle generation.
    pub handle_generation: u32,
    /// Extent in voxels.
    pub dims: GridDims,
    /// Pose.
    pub transform: Transform,
    /// One palette index per voxel.
    pub materials: *const u8,
    /// Voxels at `materials`.
    pub material_count: usize,
    /// The palette.
    pub palette: *const Material,
    /// Entries at `palette`.
    pub palette_count: usize,
    /// Content version.
    pub version: u64,
    /// Pose version.
    pub transform_version: u64,
}

/// Mirrors `RenderBridgeWorldVolume`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WorldVolumeC {
    /// One when the volume is used.
    pub enabled: u32,
    /// Corner of the volume.
    pub origin: Vec3,
    /// Extent in cells.
    pub dims: WorldVolumeDims,
}

/// Mirrors `RenderBridgeParticleStyle`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ParticleStyleC {
    /// [`ParticleSprite`] discriminant.
    pub sprite: u32,
    /// [`ParticleBillboard`] discriminant.
    pub billboard: u32,
    /// [`ParticleShading`] discriminant.
    pub shading: u32,
    /// [`ParticleBlend`] discriminant.
    pub blend: u32,
    /// [`ParticleLayer`] discriminant.
    pub layer: u32,
    /// Size.
    pub size: f32,
    /// Brightness.
    pub energy: f32,
    /// Self illumination.
    pub emission: f32,
    /// Streak length in seconds of velocity.
    pub velocity_stretch: f32,
    /// Soft fade distance.
    pub soft_distance: f32,
    /// Volumetric density.
    pub density: f32,
    /// Ambient share.
    pub ambient_share: f32,
    /// Scattering anisotropy.
    pub scatter_anisotropy: f32,
    /// Least scattering.
    pub scatter_floor: f32,
    /// The `STYLE_*` bits.
    pub flags: u32,
}

/// Mirrors `RenderBridgeParticleImpact`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ParticleImpactC {
    /// Bursts shown.
    pub count: u32,
    /// The burst's style.
    pub style: ParticleStyleC,
    /// Seconds a burst lives.
    pub lifetime: f32,
    /// Base size.
    pub size: f32,
    /// Smallest scale.
    pub scale_minimum: f32,
    /// Largest scale.
    pub scale_maximum: f32,
    /// Colour over life.
    pub color: [Color; PARTICLE_IMPACT_SAMPLES],
    /// Opacity over life.
    pub alpha: [f32; PARTICLE_IMPACT_SAMPLES],
    /// Scale over life.
    pub scale: [f32; PARTICLE_IMPACT_SAMPLES],
}

/// Mirrors `RenderBridgeFieldSettings`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FieldSettingsC {
    /// One when the effect is a field.
    pub enabled: u32,
    /// Box size.
    pub extents: Vec3,
    /// Particles per cubic metre.
    pub density: f32,
    /// Fall velocity.
    pub velocity: Vec3,
    /// Random share of the speed.
    pub speed_random: f32,
    /// Random share of the size.
    pub size_random: f32,
    /// Sway amplitude.
    pub sway: Vec3,
    /// Sway frequency.
    pub sway_frequency: f32,
    /// Twinkle strength.
    pub twinkle: f32,
    /// Twinkle rate.
    pub twinkle_rate: f32,
    /// Opacity.
    pub alpha: f32,
    /// Edge fade share.
    pub edge_fade: f32,
    /// Near fade start.
    pub near_fade_start: f32,
    /// Near fade end.
    pub near_fade_end: f32,
    /// Smallest width in pixels.
    pub minimum_pixels: f32,
    /// [`ParticleFieldCover`] discriminant.
    pub cover: u32,
    /// Share of particles that make impacts.
    pub impact_ratio: f32,
}

/// Mirrors the C++ `ParticleFieldState`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FieldStateC {
    /// Integrated travel.
    pub travel: Vec3,
    /// Integrated drift.
    pub drift: Vec3,
    /// Phases.
    pub phase: Vec3,
    /// Wrapped clock.
    pub clock: f32,
}

/// Mirrors `RenderBridgeParticleField`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ParticleFieldC {
    /// The authored field settings.
    pub field: FieldSettingsC,
    /// The particles' style.
    pub style: ParticleStyleC,
    /// Box centre.
    pub center: Vec3,
    /// Wind.
    pub wind: Vec3,
    /// Colour.
    pub color: Color,
    /// Stream seed.
    pub seed: u32,
    /// Particle count.
    pub count: u32,
    /// Carried motion.
    pub state: FieldStateC,
    /// Initial colour ramp.
    pub palette: [Color; PARTICLE_FIELD_RAMP_SAMPLES],
    /// Opacity of the ramp.
    pub palette_alpha: [f32; PARTICLE_FIELD_RAMP_SAMPLES],
    /// Impact bursts.
    pub impact: ParticleImpactC,
}

/// Mirrors `RenderBridgeFrame`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RenderFrameC {
    /// One when `camera` holds the current camera.
    pub has_camera: u32,
    /// The camera.
    pub camera: CameraC,
    /// The world volume.
    pub world_volume: WorldVolumeC,
    /// The environment.
    pub environment: EnvironmentC,
    /// The weather.
    pub weather: WeatherC,
    /// The lights.
    pub lights: *const LightC,
    /// Lights at `lights`.
    pub light_count: usize,
    /// The grids.
    pub grids: *const GridC,
    /// Grids at `grids`.
    pub grid_count: usize,
    /// The particle styles.
    pub particle_styles: *const ParticleStyleC,
    /// Styles at `particle_styles`.
    pub particle_style_count: usize,
    /// The simulated particles, in the C++ `RenderParticle` layout.
    pub particles: *const Particle,
    /// Particles at `particles`.
    pub particle_count: usize,
    /// The particle fields.
    pub particle_fields: *const ParticleFieldC,
    /// Fields at `particle_fields`.
    pub particle_field_count: usize,
    /// Render width in pixels.
    pub extent_width: u32,
    /// Render height in pixels.
    pub extent_height: u32,
    /// Seconds since the previous frame.
    pub delta_seconds: f32,
}

const _: () = {
    assert!(size_of::<CameraC>() == 128);
    assert!(std::mem::offset_of!(CameraC, view_projection) == 60);
    assert!(size_of::<LightC>() == 76);
    assert!(size_of::<FogC>() == 40);
    assert!(size_of::<CloudsC>() == 88);
    assert!(size_of::<AtmosphereC>() == 36);
    assert!(size_of::<AutoExposureC>() == 16);
    assert!(size_of::<EnvironmentC>() == 368);
    assert!(std::mem::offset_of!(EnvironmentC, fog) == 172);
    assert!(std::mem::offset_of!(EnvironmentC, weather_map_pixels) == 344);
    assert!(size_of::<WeatherC>() == 60);
    assert!(size_of::<GridC>() == 120);
    assert!(std::mem::offset_of!(GridC, materials) == 72);
    assert!(size_of::<WorldVolumeC>() == 28);
    assert!(size_of::<ParticleStyleC>() == 60);
    assert!(size_of::<ParticleImpactC>() == 240);
    assert!(size_of::<FieldSettingsC>() == 92);
    assert!(size_of::<FieldStateC>() == 40);
    assert!(size_of::<ParticleFieldC>() == 732);
    assert!(std::mem::offset_of!(ParticleFieldC, impact) == 492);
    assert!(size_of::<Particle>() == 60);
    assert!(std::mem::offset_of!(Particle, style) == 48);
    assert!(size_of::<Material>() == 48);
    assert!(std::mem::offset_of!(Material, transmission) == 44);
    assert!(size_of::<Transform>() == 48);
    assert!(size_of::<RenderFrameC>() == 688);
    assert!(std::mem::offset_of!(RenderFrameC, environment) == 160);
    assert!(std::mem::offset_of!(RenderFrameC, lights) == 592);
    assert!(std::mem::offset_of!(RenderFrameC, extent_width) == 672);
};

/// The `count` elements at `pointer` as a slice; empty for a zero count, an
/// error for a null pointer with a nonzero count.
///
/// # Safety
///
/// When `count` is nonzero, `pointer` must point to `count` initialised
/// elements that stay valid and unchanged for `'a`.
unsafe fn elements<'a, T>(pointer: *const T, count: usize) -> Result<&'a [T], WireError> {
    if count == 0 {
        return Ok(&[]);
    }
    if pointer.is_null() {
        return Err(WireError::Null);
    }
    // SAFETY: the pointer is not null and the caller guarantees `count`
    // elements valid for `'a`.
    Ok(unsafe { slice::from_raw_parts(pointer, count) })
}

/// Reads an enumeration from its discriminant among `values`, which are listed
/// in discriminant order.
fn enumeration<T: Copy>(discriminant: u32, values: &[T]) -> Result<T, WireError> {
    values
        .get(discriminant as usize)
        .copied()
        .ok_or(WireError::Enum)
}

/// Whether a flag word is set.
fn set(value: u32) -> bool {
    value != 0
}

/// Reads a camera.
fn camera(value: &CameraC) -> Camera {
    Camera {
        position: value.position,
        right: value.right,
        up: value.up,
        forward: value.forward,
        near_half_extents: value.near_half_extents,
        z_near: value.z_near,
        view_projection: value.view_projection,
        orthographic: set(value.orthographic),
    }
}

/// Reads a light.
fn light(value: &LightC) -> Result<Light, WireError> {
    Ok(Light {
        kind: enumeration(
            value.kind,
            &[LightKind::Directional, LightKind::Point, LightKind::Spot],
        )?,
        position: value.position,
        direction: value.direction,
        color: value.color,
        energy: value.energy,
        range: value.range,
        spot_angle_degrees: value.spot_angle_degrees,
        spot_angle_blend: value.spot_angle_blend,
        source_radius: value.source_radius,
        transmittance: value.transmittance,
        shadow: value.flags & LIGHT_SHADOW != 0,
        casts_cloud_shadow: value.flags & LIGHT_CASTS_CLOUD_SHADOW != 0,
        cloud_shadow: value.flags & LIGHT_CLOUD_SHADOW != 0,
        lights_scene: value.flags & LIGHT_LIGHTS_SCENE != 0,
        in_sky: value.flags & LIGHT_IN_SKY != 0,
    })
}

/// Reads the fog.
fn fog(value: &FogC) -> Fog {
    Fog {
        enabled: set(value.enabled),
        color: value.color,
        density: value.density,
        height: value.height,
        falloff: value.falloff,
        anisotropy: value.anisotropy,
        distance: value.distance,
        ambient: value.ambient,
    }
}

/// Reads the clouds.
fn clouds(value: &CloudsC) -> Clouds {
    Clouds {
        enabled: set(value.enabled),
        coverage: value.coverage,
        density: value.density,
        cloud_type: value.cloud_type,
        bottom: value.bottom,
        thickness: value.thickness,
        erosion: value.erosion,
        wind: value.wind,
        shadow: value.shadow,
        shape_scale: value.shape_scale,
        detail_scale: value.detail_scale,
        weather_scale: value.weather_scale,
        extinction: value.extinction,
        forward_scattering: value.forward_scattering,
        back_scattering: value.back_scattering,
        back_weight: value.back_weight,
        sun_scale: value.sun_scale,
        ambient_scale: value.ambient_scale,
        ambient_dimming: value.ambient_dimming,
        shadow_extent: value.shadow_extent,
    }
}

/// Reads the environment, borrowing the weather map's pixels.
///
/// # Safety
///
/// The weather map's pixel pointer must satisfy [`elements`] for `'a`.
unsafe fn environment<'a>(value: &EnvironmentC) -> Result<Environment<'a>, WireError> {
    // SAFETY: guaranteed by the caller.
    let pixels = unsafe { elements(value.weather_map_pixels, value.weather_map_byte_count) }?;
    let cloud_weather_map =
        (value.weather_map_key != 0 && !pixels.is_empty()).then_some(WeatherMap {
            key: value.weather_map_key,
            width: value.weather_map_width,
            height: value.weather_map_height,
            pixels,
        });
    let atmosphere = &value.atmosphere;
    Ok(Environment {
        background_mode: enumeration(
            value.background_mode,
            &[BackgroundMode::Color, BackgroundMode::Sky],
        )?,
        background: value.background,
        ambient: value.ambient,
        ambient_energy: value.ambient_energy,
        ambient_source: enumeration(
            value.ambient_source,
            &[AmbientSource::Color, AmbientSource::Sky],
        )?,
        sky_model: enumeration(value.sky_model, &[SkyModel::Gradient, SkyModel::Physical])?,
        sky_top: value.sky_top,
        sky_horizon: value.sky_horizon,
        sky_ground: value.sky_ground,
        sky_energy: value.sky_energy,
        sky_haze: value.sky_haze,
        star_energy: value.star_energy,
        star_axis: value.star_axis,
        star_rotation: value.star_rotation,
        ao_enabled: set(value.ao_enabled),
        ao_distance: value.ao_distance,
        ao_intensity: value.ao_intensity,
        soft_shadows_enabled: set(value.soft_shadows_enabled),
        shadow_softness: value.shadow_softness,
        taa_enabled: set(value.taa_enabled),
        taa_history_weight: value.taa_history_weight,
        bloom_enabled: set(value.bloom_enabled),
        bloom_threshold: value.bloom_threshold,
        bloom_intensity: value.bloom_intensity,
        exposure: value.exposure,
        exposure_mode: enumeration(
            value.exposure_mode,
            &[ExposureMode::Manual, ExposureMode::Auto],
        )?,
        auto_exposure: AutoExposure {
            minimum: value.auto_exposure.minimum,
            maximum: value.auto_exposure.maximum,
            speed: value.auto_exposure.speed,
            key: value.auto_exposure.key,
        },
        tonemapper: enumeration(value.tonemapper, &[Tonemapper::Linear, Tonemapper::Aces])?,
        fog: fog(&value.fog),
        clouds: clouds(&value.clouds),
        atmosphere: Atmosphere {
            planet_radius: atmosphere.planet_radius,
            height: atmosphere.height,
            rayleigh: atmosphere.rayleigh,
            rayleigh_height: atmosphere.rayleigh_height,
            mie_height: atmosphere.mie_height,
            mie_anisotropy: atmosphere.mie_anisotropy,
            ozone: atmosphere.ozone,
        },
        cloud_weather_map,
    })
}

/// Reads the weather.
fn weather(value: &WeatherC) -> Weather {
    Weather {
        wind: value.wind,
        surface: SurfaceWeather {
            wetness: value.wetness,
            puddles: value.puddles,
            snow: value.snow,
            covered_wetness: value.covered_wetness,
            snow_color: value.snow_color,
        },
        lightning: Lightning {
            flash: value.flash,
            color: value.lightning_color,
        },
        cover_extent: value.cover_extent,
    }
}

/// Reads a grid, borrowing its voxels and palette.
///
/// # Safety
///
/// The grid's pointers must satisfy [`elements`] for `'a`.
unsafe fn grid<'a>(value: &GridC) -> Result<Grid<'a>, WireError> {
    let voxels = u64::from(value.dims.x) * u64::from(value.dims.y) * u64::from(value.dims.z);
    if voxels != value.material_count as u64 || value.palette_count != PALETTE_SIZE {
        return Err(WireError::Grid);
    }
    // SAFETY: guaranteed by the caller.
    let materials = unsafe { elements(value.materials, value.material_count) }?;
    // SAFETY: guaranteed by the caller.
    let palette = unsafe { elements(value.palette, value.palette_count) }?;
    Ok(Grid {
        handle: GridHandle {
            index: value.handle_index,
            generation: value.handle_generation,
        },
        dims: value.dims,
        transform: value.transform,
        materials,
        palette,
        version: value.version,
        transform_version: value.transform_version,
    })
}

/// Reads a particle style.
pub(super) fn style(value: &ParticleStyleC) -> Result<ParticleStyle, WireError> {
    Ok(ParticleStyle {
        sprite: enumeration(
            value.sprite,
            &[
                ParticleSprite::Soft,
                ParticleSprite::Disc,
                ParticleSprite::Smoke,
                ParticleSprite::Cube,
                ParticleSprite::Streak,
                ParticleSprite::Ring,
            ],
        )?,
        billboard: enumeration(
            value.billboard,
            &[
                ParticleBillboard::Camera,
                ParticleBillboard::Velocity,
                ParticleBillboard::Horizontal,
            ],
        )?,
        shading: enumeration(
            value.shading,
            &[
                ParticleShading::Unlit,
                ParticleShading::Lit,
                ParticleShading::Volumetric,
                ParticleShading::Analytic,
            ],
        )?,
        blend: enumeration(
            value.blend,
            &[ParticleBlend::Alpha, ParticleBlend::Additive],
        )?,
        layer: enumeration(value.layer, &[ParticleLayer::Scene, ParticleLayer::Sharp])?,
        size: value.size,
        energy: value.energy,
        emission: value.emission,
        velocity_stretch: value.velocity_stretch,
        soft_distance: value.soft_distance,
        density: value.density,
        ambient_share: value.ambient_share,
        scatter_anisotropy: value.scatter_anisotropy,
        scatter_floor: value.scatter_floor,
        self_shadow: value.flags & STYLE_SELF_SHADOW != 0,
        receive_shadows: value.flags & STYLE_RECEIVE_SHADOWS != 0,
        cast_shadows: value.flags & STYLE_CAST_SHADOWS != 0,
    })
}

/// Reads the settings of a particle field.
pub(super) fn field_settings(settings: &FieldSettingsC) -> Result<FieldSettings, WireError> {
    Ok(FieldSettings {
        enabled: set(settings.enabled),
        extents: settings.extents,
        density: settings.density,
        velocity: settings.velocity,
        speed_random: settings.speed_random,
        size_random: settings.size_random,
        sway: settings.sway,
        sway_frequency: settings.sway_frequency,
        twinkle: settings.twinkle,
        twinkle_rate: settings.twinkle_rate,
        alpha: settings.alpha,
        edge_fade: settings.edge_fade,
        near_fade_start: settings.near_fade_start,
        near_fade_end: settings.near_fade_end,
        minimum_pixels: settings.minimum_pixels,
        cover: enumeration(
            settings.cover,
            &[ParticleFieldCover::Ignore, ParticleFieldCover::Stop],
        )?,
        impact_ratio: settings.impact_ratio,
    })
}

/// Reads a particle field.
fn particle_field(value: &ParticleFieldC) -> Result<ParticleField, WireError> {
    let impact = &value.impact;
    Ok(ParticleField {
        field: field_settings(&value.field)?,
        style: style(&value.style)?,
        center: value.center,
        wind: value.wind,
        color: value.color,
        seed: value.seed,
        count: value.count,
        state: FieldState {
            travel: value.state.travel,
            drift: value.state.drift,
            phase: value.state.phase,
            clock: value.state.clock,
        },
        palette: value.palette,
        palette_alpha: value.palette_alpha,
        impact: ParticleImpact {
            count: impact.count,
            style: style(&impact.style)?,
            lifetime: impact.lifetime,
            size: impact.size,
            scale_minimum: impact.scale_minimum,
            scale_maximum: impact.scale_maximum,
            color: impact.color,
            alpha: impact.alpha,
            scale: impact.scale,
        },
    })
}

/// Reads a wire frame into a [`RenderFrame`] that borrows the voxels,
/// palettes, particles and weather map in place.
///
/// # Safety
///
/// Every pointer of `wire` with a nonzero count, the grids' and the weather
/// map's included, must point to that many initialised elements that stay
/// valid and unchanged for `'a`.
pub unsafe fn frame_from_wire<'a>(wire: &RenderFrameC) -> Result<RenderFrame<'a>, WireError> {
    // SAFETY: guaranteed by the caller.
    let lights = unsafe { elements(wire.lights, wire.light_count) }?;
    // SAFETY: guaranteed by the caller.
    let grids = unsafe { elements(wire.grids, wire.grid_count) }?;
    // SAFETY: guaranteed by the caller.
    let styles = unsafe { elements(wire.particle_styles, wire.particle_style_count) }?;
    // SAFETY: guaranteed by the caller.
    let particles: &'a [Particle] = unsafe { elements(wire.particles, wire.particle_count) }?;
    // SAFETY: guaranteed by the caller.
    let fields = unsafe { elements(wire.particle_fields, wire.particle_field_count) }?;
    let volume = &wire.world_volume;
    Ok(RenderFrame {
        camera: set(wire.has_camera).then(|| camera(&wire.camera)),
        world_volume: WorldVolume {
            enabled: set(volume.enabled),
            origin: volume.origin,
            dims: volume.dims,
        },
        lights: lights.iter().map(light).collect::<Result<_, _>>()?,
        // SAFETY: guaranteed by the caller.
        environment: unsafe { environment(&wire.environment) }?,
        weather: weather(&wire.weather),
        grids: grids
            .iter()
            // SAFETY: guaranteed by the caller.
            .map(|value| unsafe { grid(value) })
            .collect::<Result<_, _>>()?,
        particle_styles: styles.iter().map(style).collect::<Result<_, _>>()?,
        particles,
        particle_fields: fields
            .iter()
            .map(particle_field)
            .collect::<Result<_, _>>()?,
        extent: Extent {
            width: wire.extent_width,
            height: wire.extent_height,
        },
        delta_seconds: wire.delta_seconds,
    })
}

/// Checks that a wire frame can be read: every array present, every
/// enumeration known and every grid's voxel and palette counts consistent.
/// Returns zero when it can, otherwise the status of the first problem: a
/// class of 2 is `std::invalid_argument`.
///
/// # Safety
///
/// `frame` must be null or point to a [`RenderFrameC`] whose pointers satisfy
/// [`frame_from_wire`] for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_render_frame_check(frame: *const RenderFrameC) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if frame.is_null() {
            return STATUS_NULL;
        }
        // SAFETY: the caller guarantees `frame` and the memory it points to.
        match unsafe { frame_from_wire(&*frame) } {
            Ok(_) => STATUS_OK,
            Err(error) => error.status(),
        }
    }))
    .unwrap_or(STATUS_PANIC)
}
