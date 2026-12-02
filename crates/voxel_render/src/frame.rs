//! The per-frame snapshot the world renderer draws, a plain
//! data block.
//!
//! A [`RenderFrame`] is plain data. It borrows the voxels and palettes of its
//! grids, and its simulated particles, from whoever built it, so it cannot
//! outlive them; everything else it holds by value. Enumerations carry the
//! discriminants of the enums they mirror, which is what the frame block
//! and the particle records hand to the shaders.

use voxel_math::{Transform, Vec3, select_clamp};

pub use crate::math::{Color, Mat4, Vec2};

/// Edge length of a voxel in metres.
pub const VOXEL_SIZE_METERS: f32 = 0.1;

/// Palette entries of every grid.
pub const PALETTE_SIZE: usize = 256;

/// Samples of the colour, opacity and scale curves of an impact burst.
pub const PARTICLE_IMPACT_SAMPLES: usize = 8;

/// Samples of the initial colour ramp of a particle field.
pub const PARTICLE_FIELD_RAMP_SAMPLES: usize = 16;

/// Smallest side of the cover map in metres.
pub const MIN_COVER_EXTENT: f32 = 16.0;

/// Largest side of the cover map in metres.
pub const MAX_COVER_EXTENT: f32 = 512.0;

/// Size of a render target in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Camera pose, projection and clip data captured for one frame; laid out as
/// `RenderCamera`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Camera {
    /// World position of the view.
    pub position: Vec3,
    /// Unit vector to the right of the view.
    pub right: Vec3,
    /// Unit vector above the view.
    pub up: Vec3,
    /// Unit vector the camera looks along.
    pub forward: Vec3,
    /// Half the width and height of the view volume at the near plane.
    pub near_half_extents: Vec2,
    /// Distance of the near plane in metres.
    pub z_near: f32,
    /// World to clip matrix in the renderer's Vulkan convention: Y down,
    /// and reversed depth, near at one and far at zero.
    pub view_projection: Mat4,
    /// Whether the projection is orthographic.
    pub orthographic: bool,
}

/// Kinds of light the renderer shades.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum LightKind {
    /// A light at infinity.
    #[default]
    Directional = 0,
    /// An omnidirectional light with a range.
    Point = 1,
    /// A cone light with a range.
    Spot = 2,
}

/// A light's pose, colour and shadowing flags for one frame; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// What kind of light it is.
    pub kind: LightKind,
    /// World position.
    pub position: Vec3,
    /// Unit direction the light faces.
    pub direction: Vec3,
    /// Colour.
    pub color: Color,
    /// Energy.
    pub energy: f32,
    /// Reach in metres; zero for a directional light.
    pub range: f32,
    /// Cone angle in degrees.
    pub spot_angle_degrees: f32,
    /// Softness of the cone edge.
    pub spot_angle_blend: f32,
    /// Radius of the emitter, or the tangent of half the angular size of a
    /// directional light.
    pub source_radius: f32,
    /// Share of the light that reaches the scene through the atmosphere.
    pub transmittance: Vec3,
    /// Whether the light casts shadows.
    pub shadow: bool,
    /// Whether the light may cast cloud shadows.
    pub casts_cloud_shadow: bool,
    /// Whether this is the light chosen to cast the cloud shadow.
    pub cloud_shadow: bool,
    /// Whether the light shines on the scene.
    pub lights_scene: bool,
    /// Whether the light draws a disc in the sky.
    pub in_sky: bool,
}

impl Default for Light {
    /// Returns the default: a black directional light that lets every
    /// colour through the atmosphere.
    fn default() -> Self {
        Self {
            kind: LightKind::Directional,
            position: Vec3::ZERO,
            direction: Vec3::ZERO,
            color: Color::WHITE,
            energy: 0.0,
            range: 0.0,
            spot_angle_degrees: 0.0,
            spot_angle_blend: 0.0,
            source_radius: 0.0,
            transmittance: Vec3::new(1.0, 1.0, 1.0),
            shadow: false,
            casts_cloud_shadow: false,
            cloud_shadow: false,
            lights_scene: false,
            in_sky: false,
        }
    }
}

/// What fills the screen behind the scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum BackgroundMode {
    /// A flat colour.
    Color = 0,
    /// The sky.
    #[default]
    Sky = 1,
}

/// Where ambient light comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum AmbientSource {
    /// A flat colour.
    Color = 0,
    /// The sky.
    #[default]
    Sky = 1,
}

/// Tone mapping curve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Tonemapper {
    /// No curve.
    Linear = 0,
    /// The ACES fit.
    Aces = 1,
    /// One minus the exponential of the negated colour, a soft shoulder
    /// that never clips.
    #[default]
    Exponential = 2,
}

/// Sky rendering model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum SkyModel {
    /// Horizon, top and ground colours.
    #[default]
    Gradient = 0,
    /// Single scattering through the atmosphere.
    Physical = 1,
}

/// How exposure is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ExposureMode {
    /// The authored exposure.
    #[default]
    Manual = 0,
    /// The authored exposure times one metered from the image.
    Auto = 1,
}

/// Distance and height fog settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    /// Whether fog is drawn.
    pub enabled: bool,
    /// Scattering colour.
    pub color: Color,
    /// Extinction at the reference height.
    pub density: f32,
    /// Reference height in metres.
    pub height: f32,
    /// How fast the fog thins above its height.
    pub falloff: f32,
    /// Henyey-Greenstein anisotropy.
    pub anisotropy: f32,
    /// How far fog is marched in metres.
    pub distance: f32,
    /// Share of the ambient light the fog scatters.
    pub ambient: f32,
}

impl Default for Fog {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            color: Color::new(0.82, 0.86, 0.92),
            density: 0.03,
            height: 0.0,
            falloff: 0.2,
            anisotropy: 0.6,
            distance: 60.0,
            ambient: 1.0,
        }
    }
}

/// Physical atmosphere scattering parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Atmosphere {
    /// Planet radius in metres.
    pub planet_radius: f32,
    /// Depth of the atmosphere in metres.
    pub height: f32,
    /// Rayleigh scattering tint.
    pub rayleigh: Color,
    /// Rayleigh scale height in metres.
    pub rayleigh_height: f32,
    /// Mie scale height in metres.
    pub mie_height: f32,
    /// Mie anisotropy.
    pub mie_anisotropy: f32,
    /// Ozone absorption scale.
    pub ozone: f32,
}

impl Default for Atmosphere {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            planet_radius: 6_360_000.0,
            height: 100_000.0,
            rayleigh: Color::WHITE,
            rayleigh_height: 8000.0,
            mie_height: 1200.0,
            mie_anisotropy: 0.8,
            ozone: 1.0,
        }
    }
}

/// Volumetric cloud settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clouds {
    /// Whether clouds are drawn.
    pub enabled: bool,
    /// Share of the sky covered.
    pub coverage: f32,
    /// Density scale.
    pub density: f32,
    /// Cloud type, from stratus to cumulus.
    pub cloud_type: f32,
    /// Base of the layer in metres.
    pub bottom: f32,
    /// Thickness of the layer in metres.
    pub thickness: f32,
    /// Detail erosion.
    pub erosion: f32,
    /// Wind velocity in metres per second.
    pub wind: Vec3,
    /// Cloud shadow strength.
    pub shadow: f32,
    /// Size of the shape noise in metres.
    pub shape_scale: f32,
    /// Size of the detail noise in metres.
    pub detail_scale: f32,
    /// Size of the weather map in metres.
    pub weather_scale: f32,
    /// Extinction scale.
    pub extinction: f32,
    /// Forward lobe anisotropy.
    pub forward_scattering: f32,
    /// Back lobe anisotropy.
    pub back_scattering: f32,
    /// Weight of the back lobe.
    pub back_weight: f32,
    /// Scale of the sun term.
    pub sun_scale: f32,
    /// Scale of the ambient term.
    pub ambient_scale: f32,
    /// How much coverage dims the ambient light.
    pub ambient_dimming: f32,
    /// Side of the cloud shadow map in metres.
    pub shadow_extent: f32,
}

impl Default for Clouds {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            coverage: 0.45,
            density: 1.0,
            cloud_type: 0.75,
            bottom: 1500.0,
            thickness: 2500.0,
            erosion: 1.0,
            wind: Vec3::new(36.0, 1.5, 12.0),
            shadow: 1.0,
            shape_scale: 6000.0,
            detail_scale: 1500.0,
            weather_scale: 40000.0,
            extinction: 0.06,
            forward_scattering: 0.7,
            back_scattering: -0.25,
            back_weight: 0.3,
            sun_scale: 2.0,
            ambient_scale: 0.7,
            ambient_dimming: 0.4,
            shadow_extent: 4096.0,
        }
    }
}

/// Limits and adaptation of automatic exposure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoExposure {
    /// Lowest exposure multiplier.
    pub minimum: f32,
    /// Highest exposure multiplier.
    pub maximum: f32,
    /// The share of the way to the wanted exposure made per second.
    pub speed: f32,
    /// Brightness the metered brightness of the image is brought to.
    pub key: f32,
}

impl Default for AutoExposure {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            minimum: 1.0,
            maximum: 5.0,
            speed: 3.0,
            key: 0.5,
        }
    }
}

/// Lens blur of what lies nearer or farther than the focus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthOfField {
    /// Whether depth of field is drawn.
    pub enabled: bool,
    /// Whether the focus follows the distance the middle of the view sees.
    pub auto_focus: bool,
    /// Focus distance in metres when the focus is manual.
    pub focus_distance: f32,
    /// Lens aperture in metres: the blur diameter, as a share of the image
    /// height, per dioptre away from the focus.
    pub aperture: f32,
    /// Largest blur radius in pixels.
    pub max_radius: f32,
}

impl Default for DepthOfField {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            auto_focus: true,
            focus_distance: 10.0,
            aperture: 0.02,
            max_radius: 12.0,
        }
    }
}

/// Blur along the screen motion of each pixel over the open shutter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionBlur {
    /// Whether motion blur is drawn.
    pub enabled: bool,
    /// Share of a frame the shutter stays open.
    pub shutter: f32,
}

impl Default for MotionBlur {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            shutter: 0.5,
        }
    }
}

/// An RGBA8 image whose red channel is cloud coverage and green channel cloud
/// type, borrowed for the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherMap<'a> {
    /// What names the map: a different key means a different map, and the
    /// texture is copied again.
    pub key: u64,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Four bytes per pixel, rows from the top.
    pub pixels: &'a [u8],
}

/// Sky, ambient, fog, cloud, exposure and post-processing settings for one
/// frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment<'a> {
    /// What fills the background.
    pub background_mode: BackgroundMode,
    /// Flat background colour.
    pub background: Color,
    /// Flat ambient colour.
    pub ambient: Color,
    /// Ambient brightness.
    pub ambient_energy: f32,
    /// Where ambient light comes from.
    pub ambient_source: AmbientSource,
    /// Sky rendering model.
    pub sky_model: SkyModel,
    /// Gradient colour at the zenith.
    pub sky_top: Color,
    /// Gradient colour at the horizon.
    pub sky_horizon: Color,
    /// Gradient colour below the horizon, and the ground albedo of the
    /// physical sky.
    pub sky_ground: Color,
    /// Sky brightness.
    pub sky_energy: f32,
    /// Mie haze of the physical sky.
    pub sky_haze: f32,
    /// Star brightness.
    pub star_energy: f32,
    /// Unit axis the stars turn about.
    pub star_axis: Vec3,
    /// Star rotation in degrees.
    pub star_rotation: f32,
    /// Whether ambient occlusion is traced.
    pub ao_enabled: bool,
    /// Reach of ambient occlusion rays in metres.
    pub ao_distance: f32,
    /// Strength of ambient occlusion.
    pub ao_intensity: f32,
    /// Whether shadows are soft.
    pub soft_shadows_enabled: bool,
    /// Scale of the light disc shadow rays sample.
    pub shadow_softness: f32,
    /// Whether temporal anti-aliasing runs.
    pub taa_enabled: bool,
    /// Largest share of history temporal anti-aliasing keeps.
    pub taa_history_weight: f32,
    /// Whether bloom runs.
    pub bloom_enabled: bool,
    /// Linear HDR brightness where bloom starts.
    pub bloom_threshold: f32,
    /// Bloom strength.
    pub bloom_intensity: f32,
    /// Exposure multiplier.
    pub exposure: f32,
    /// How exposure is chosen.
    pub exposure_mode: ExposureMode,
    /// Limits of automatic exposure.
    pub auto_exposure: AutoExposure,
    /// Tone mapping curve.
    pub tonemapper: Tonemapper,
    /// How much of its colour the exposed image keeps: grey at zero, as
    /// rendered at one.
    pub saturation: f32,
    /// The colour the exposed image is multiplied by before the tone curve.
    pub color_balance: Color,
    /// Scale of the display gamma: below one darkens the midtones, above one
    /// lifts them.
    pub gamma: f32,
    /// Depth of field.
    pub depth_of_field: DepthOfField,
    /// Motion blur.
    pub motion_blur: MotionBlur,
    /// Height fog.
    pub fog: Fog,
    /// Volumetric clouds.
    pub clouds: Clouds,
    /// Physical atmosphere.
    pub atmosphere: Atmosphere,
    /// The image that drives cloud coverage, when there is one.
    pub cloud_weather_map: Option<WeatherMap<'a>>,
}

impl Default for Environment<'_> {
    /// Returns the default scene environment.
    fn default() -> Self {
        Self {
            background_mode: BackgroundMode::Sky,
            background: Color::new(0.018, 0.024, 0.035),
            ambient: Color::new(0.35, 0.38, 0.45),
            ambient_energy: 1.0,
            ambient_source: AmbientSource::Sky,
            sky_model: SkyModel::Gradient,
            sky_top: Color::new(0.25, 0.45, 0.85),
            sky_horizon: Color::new(0.65, 0.75, 0.90),
            sky_ground: Color::new(0.20, 0.18, 0.16),
            sky_energy: 1.0,
            sky_haze: 1.0,
            star_energy: 0.0,
            star_axis: Vec3::new(1.0, 0.0, 0.0),
            star_rotation: 0.0,
            ao_enabled: true,
            ao_distance: 2.4,
            ao_intensity: 1.0,
            soft_shadows_enabled: true,
            shadow_softness: 1.0,
            taa_enabled: true,
            taa_history_weight: 0.92,
            bloom_enabled: true,
            bloom_threshold: 1.0,
            bloom_intensity: 0.08,
            exposure: 1.0,
            exposure_mode: ExposureMode::Manual,
            auto_exposure: AutoExposure::default(),
            tonemapper: Tonemapper::Exponential,
            saturation: 1.0,
            color_balance: Color::WHITE,
            gamma: 1.0,
            depth_of_field: DepthOfField::default(),
            motion_blur: MotionBlur::default(),
            fog: Fog::default(),
            clouds: Clouds::default(),
            atmosphere: Atmosphere::default(),
            cloud_weather_map: None,
        }
    }
}

/// Wetness, puddles and snow applied to world surfaces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceWeather {
    /// How wet exposed surfaces are.
    pub wetness: f32,
    /// Share of flat exposed ground under puddles.
    pub puddles: f32,
    /// Share of exposed voxels under snow.
    pub snow: f32,
    /// How wet covered surfaces are.
    pub covered_wetness: f32,
    /// Colour of snow.
    pub snow_color: Color,
}

impl Default for SurfaceWeather {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            wetness: 0.0,
            puddles: 0.0,
            snow: 0.0,
            covered_wetness: 0.15,
            snow_color: Color::new(0.92, 0.94, 0.98),
        }
    }
}

/// A lightning flash intensity and tint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lightning {
    /// Flash brightness.
    pub flash: f32,
    /// Flash colour.
    pub color: Color,
}

impl Default for Lightning {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            flash: 0.0,
            color: Color::new(0.75, 0.82, 1.0),
        }
    }
}

/// Scene-wide weather state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    /// Wind velocity.
    pub wind: Vec3,
    /// Surface weather.
    pub surface: SurfaceWeather,
    /// Lightning.
    pub lightning: Lightning,
    /// Side of the cover map in metres.
    pub cover_extent: f32,
}

impl Default for Weather {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            wind: Vec3::ZERO,
            surface: SurfaceWeather::default(),
            lightning: Lightning::default(),
            cover_extent: 96.0,
        }
    }
}

impl Weather {
    /// Fastest wind speed in metres per second.
    pub const MAX_WIND_SPEED: f32 = 200.0;
    /// Smallest side of the cover map in metres.
    pub const MIN_COVER_EXTENT: f32 = 16.0;
    /// Largest side of the cover map in metres.
    pub const MAX_COVER_EXTENT: f32 = 512.0;

    /// Sets the wind, scaling it down to the fastest wind speed.
    pub fn set_wind(&mut self, velocity: Vec3) {
        let speed = velocity.length();
        self.wind = if speed > Self::MAX_WIND_SPEED {
            velocity * (Self::MAX_WIND_SPEED / speed)
        } else {
            velocity
        };
    }

    /// Sets the surface weather, clamping its shares to zero through one.
    pub fn set_surface(&mut self, surface: SurfaceWeather) {
        self.surface = SurfaceWeather {
            wetness: surface.wetness.clamp(0.0, 1.0),
            puddles: surface.puddles.clamp(0.0, 1.0),
            snow: surface.snow.clamp(0.0, 1.0),
            covered_wetness: surface.covered_wetness.clamp(0.0, 1.0),
            snow_color: surface.snow_color,
        };
    }

    /// Sets the lightning, keeping the flash from going negative.
    pub fn set_lightning(&mut self, lightning: Lightning) {
        self.lightning = Lightning {
            flash: lightning.flash.max(0.0),
            color: lightning.color,
        };
    }

    /// Sets the side of the cover map, clamped to the supported range.
    pub fn set_cover_extent(&mut self, meters: f32) {
        self.cover_extent = meters.clamp(Self::MIN_COVER_EXTENT, Self::MAX_COVER_EXTENT);
    }
}

/// Physical and shading properties of a palette entry, laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Linear albedo.
    pub color: Color,
    /// Density in kilograms per cubic metre.
    pub density: f32,
    /// Breaking strength.
    pub strength: f32,
    /// Friction coefficient.
    pub friction: f32,
    /// Restitution.
    pub restitution: f32,
    /// Rolling resistance.
    pub rolling_resistance: f32,
    /// Emissive intensity.
    pub emissive: f32,
    /// Surface roughness.
    pub roughness: f32,
    /// Metallic factor.
    pub metallic: f32,
    /// Share of light passed through.
    pub transmission: f32,
}

impl Default for Material {
    /// Returns the default material.
    fn default() -> Self {
        Self {
            color: Color::WHITE,
            density: 1000.0,
            strength: f32::INFINITY,
            friction: 0.6,
            restitution: 0.0,
            rolling_resistance: 0.0,
            emissive: 0.0,
            roughness: 1.0,
            metallic: 0.0,
            transmission: 0.0,
        }
    }
}

/// How full the buffer holding the voxels of every drawn grid is, as of the
/// last frame the renderer drew. A grid takes one byte per voxel, rounded up
/// to four, and a little more for its occupancy bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoxelMemory {
    /// Bytes of the buffer in use: up to the end of the last grid, so the
    /// holes grids that went away left before it count too.
    pub used_bytes: u64,
    /// The most bytes the buffer may hold on this GPU; zero before the first
    /// frame is drawn.
    pub limit_bytes: u64,
    /// Bytes the buffer would need to hold every grid of the frame:
    /// `used_bytes` and the grids left out, so over `limit_bytes` when the
    /// buffer is what they did not fit.
    pub needed_bytes: u64,
    /// Grids of the last frame that did not fit and were not drawn.
    pub refused_grids: u32,
}

impl VoxelMemory {
    /// Bytes still free below the limit.
    pub const fn free_bytes(&self) -> u64 {
        self.limit_bytes.saturating_sub(self.used_bytes)
    }
}

/// A generational handle naming a grid.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GridHandle {
    /// Slot index.
    pub index: u32,
    /// Generation of the slot.
    pub generation: u32,
}

/// Grid extent in voxels per axis.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridDims {
    /// Voxels along x.
    pub x: u32,
    /// Voxels along y.
    pub y: u32,
    /// Voxels along z.
    pub z: u32,
}

/// How much of a voxel grid the primary pass draws, for cross-fading grids
/// that cover the same ground. It is render state only: it changes neither the
/// grid's voxels nor its versions, physics, ray casts or what is saved.
///
/// A grid with an amount below one is drawn through a static screen-space
/// dither: each pixel has a fixed threshold, and the grid is drawn on the
/// pixels whose threshold is below its amount. A grid marked `complement` is
/// drawn on the pixels whose threshold is at or above one minus its amount
/// instead, so a grid of amount `f` and a complement grid of amount `1 - f`
/// share the screen with every pixel drawn by at least one of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridFade {
    /// The share of the grid's pixels drawn, in `[0, 1]`: one is fully there,
    /// zero is not drawn at all.
    amount: f32,
    /// Whether the grid takes the complementary pixels of the dither.
    complement: bool,
}

impl GridFade {
    /// The amount from which shadow, occlusion and reflection rays and the
    /// world volume count a grid as there.
    pub const CAST_THRESHOLD: f32 = 0.5;

    /// A grid that is fully there.
    pub const OPAQUE: Self = Self {
        amount: 1.0,
        complement: false,
    };

    /// A fade of `amount`, clamped to `[0, 1]`, a value that is not a number
    /// counting as one; `complement` selects the complementary dither pixels.
    pub fn new(amount: f32, complement: bool) -> Self {
        let amount = if amount.is_nan() {
            1.0
        } else {
            select_clamp(amount, 0.0, 1.0)
        };
        Self { amount, complement }
    }

    /// The share of the grid's pixels drawn, in `[0, 1]`.
    pub const fn amount(&self) -> f32 {
        self.amount
    }

    /// Whether the grid takes the complementary pixels of the dither.
    pub const fn complement(&self) -> bool {
        self.complement
    }

    /// Whether the primary pass draws any pixel of the grid.
    pub const fn is_drawn(&self) -> bool {
        self.amount > 0.0
    }

    /// Whether shadow, occlusion and reflection rays and the world volume
    /// count the grid as there: its amount is at least
    /// [`GridFade::CAST_THRESHOLD`].
    pub const fn casts(&self) -> bool {
        self.amount >= Self::CAST_THRESHOLD
    }
}

impl Default for GridFade {
    /// A grid that is fully there.
    fn default() -> Self {
        Self::OPAQUE
    }
}

/// An inclusive box of the voxels of a grid, from its lowest corner through
/// its highest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoxelBox {
    /// The lowest voxel along each axis.
    pub min: [u32; 3],
    /// The highest voxel along each axis.
    pub max: [u32; 3],
}

/// A voxel grid borrowed for the frame.
#[derive(Clone, Copy, Debug)]
pub struct Grid<'a> {
    /// The grid's handle.
    pub handle: GridHandle,
    /// Extent in voxels.
    pub dims: GridDims,
    /// The grid's pose.
    pub transform: Transform,
    /// One palette index per voxel, x fastest then y then z; zero is empty.
    pub materials: &'a [u8],
    /// The grid's palette of [`PALETTE_SIZE`] entries.
    pub palette: &'a [Material],
    /// Content version, bumped by every voxel or palette write.
    pub version: u64,
    /// Pose version, bumped when the pose changes.
    pub transform_version: u64,
    /// How much of the grid is drawn and whether it casts.
    pub fade: GridFade,
    /// The occupancy words of `materials` as [`grid_occupancy`] builds them,
    /// when whoever owns the grid built them ahead of the frame; the renderer
    /// builds them itself when there are none or their count is wrong.
    pub occupancy: Option<&'a [u32]>,
    /// Boxes that between them hold every voxel that differs from the voxels
    /// the grid had at the content version `changed_since`, when whoever owns
    /// the grid knows them; empty when it does not. A renderer that holds the
    /// voxels of that version writes the boxes and nothing else, so an edit
    /// of a large grid costs what it changed.
    pub changed: &'a [VoxelBox],
    /// The content version `changed` starts from.
    pub changed_since: u64,
}

/// Builds the occupancy words the renderer keeps beside the voxels of a grid
/// of `dims` whose voxels are `materials`, one palette index per voxel, x
/// fastest then y then z: which coarse cells of the grid hold a voxel, so rays
/// skip empty space. It needs no device and may run on any thread; hand the
/// result to the frame as [`Grid::occupancy`] to keep the renderer from
/// building it when it first draws the grid.
pub fn grid_occupancy(dims: GridDims, materials: &[u8]) -> Vec<u32> {
    crate::grid_table::build_occupancy(dims, materials)
}

/// World volume extent in voxels per axis.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldVolumeDims {
    /// Cells along x.
    pub x: u32,
    /// Cells along y.
    pub y: u32,
    /// Cells along z.
    pub z: u32,
}

/// Placement and dimensions of the world cell volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldVolume {
    /// Whether the volume is used.
    pub enabled: bool,
    /// World position of the volume corner.
    pub origin: Vec3,
    /// Extent in cells.
    pub dims: WorldVolumeDims,
}

impl Default for WorldVolume {
    /// Returns the default volume.
    fn default() -> Self {
        Self {
            enabled: true,
            origin: Vec3::new(-12.8, -1.6, -12.8),
            dims: WorldVolumeDims {
                x: 256,
                y: 64,
                z: 256,
            },
        }
    }
}

/// Shape drawn for each particle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ParticleSprite {
    /// A soft round blob.
    #[default]
    Soft = 0,
    /// A hard disc.
    Disc = 1,
    /// A billowing puff.
    Smoke = 2,
    /// A shaded cube.
    Cube = 3,
    /// A thin streak.
    Streak = 4,
    /// A ring.
    Ring = 5,
    /// Fire, drawn by its heat and not lit: the brightness of the particle's
    /// colour is its temperature, from white hot down to soot, and noise
    /// laid in the world tears its edge and veins it with heat.
    Flame = 6,
}

/// How a particle quad is oriented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ParticleBillboard {
    /// Facing the camera.
    #[default]
    Camera = 0,
    /// Stretched along the velocity.
    Velocity = 1,
    /// Lying flat.
    Horizontal = 2,
}

/// How a particle is lit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ParticleShading {
    /// Its own colour.
    #[default]
    Unlit = 0,
    /// Lit with shadows.
    Lit = 1,
    /// Lit as a self-shadowing volume.
    Volumetric = 2,
    /// Lit without rays.
    Analytic = 3,
}

/// How a particle blends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ParticleBlend {
    /// Over what is behind.
    #[default]
    Alpha = 0,
    /// Added to what is behind.
    Additive = 1,
}

/// The image a particle is drawn into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ParticleLayer {
    /// Before temporal anti-aliasing, with the scene.
    #[default]
    Scene = 0,
    /// After temporal anti-aliasing.
    Sharp = 1,
}

/// What a field particle does at cover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ParticleFieldCover {
    /// It passes through.
    Ignore = 0,
    /// It stops.
    #[default]
    Stop = 1,
}

/// Shared appearance and shading settings for a set of particles; laid out as
/// `RenderParticleStyle`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleStyle {
    /// Sprite shape.
    pub sprite: ParticleSprite,
    /// Quad orientation.
    pub billboard: ParticleBillboard,
    /// Lighting model.
    pub shading: ParticleShading,
    /// Blending.
    pub blend: ParticleBlend,
    /// Image drawn into.
    pub layer: ParticleLayer,
    /// Size in metres.
    pub size: f32,
    /// Brightness.
    pub energy: f32,
    /// Self illumination.
    pub emission: f32,
    /// Seconds of velocity a streak spans.
    pub velocity_stretch: f32,
    /// Distance over which a particle fades into geometry.
    pub soft_distance: f32,
    /// Volumetric density.
    pub density: f32,
    /// Share of ambient light.
    pub ambient_share: f32,
    /// Forward scattering anisotropy.
    pub scatter_anisotropy: f32,
    /// Least scattering in any direction.
    pub scatter_floor: f32,
    /// Whether a volume shadows itself.
    pub self_shadow: bool,
    /// Whether the world shadows it.
    pub receive_shadows: bool,
    /// Whether it shadows the world.
    pub cast_shadows: bool,
    /// Whether a sprite is cut off where a voxel lies between a point of it
    /// and the middle of its particle, so that what a wall stopped does not
    /// show on the other side of the wall.
    pub clipped: bool,
}

impl Default for ParticleStyle {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            sprite: ParticleSprite::Soft,
            billboard: ParticleBillboard::Camera,
            shading: ParticleShading::Unlit,
            blend: ParticleBlend::Alpha,
            layer: ParticleLayer::Scene,
            size: 0.0,
            energy: 1.0,
            emission: 0.0,
            velocity_stretch: 0.0,
            soft_distance: 0.0,
            density: 0.0,
            ambient_share: 0.0,
            scatter_anisotropy: 0.0,
            scatter_floor: 0.0,
            self_shadow: false,
            receive_shadows: false,
            cast_shadows: false,
            clipped: false,
        }
    }
}

/// One particle's state for a frame, referencing a style by index; laid out as
/// `RenderParticle`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// World position.
    pub position: Vec3,
    /// Size in metres.
    pub size: f32,
    /// World velocity.
    pub velocity: Vec3,
    /// Rotation in radians.
    pub angle: f32,
    /// Colour.
    pub color: Color,
    /// Opacity.
    pub alpha: f32,
    /// Index into [`RenderFrame::particle_styles`].
    pub style: u32,
    /// Seed of the particle's random values.
    pub seed: u32,
    /// How far through its life the particle is.
    pub age: f32,
}

impl Default for Particle {
    /// Returns the defaults: opaque, at the origin.
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            size: 0.0,
            velocity: Vec3::ZERO,
            angle: 0.0,
            color: Color::WHITE,
            alpha: 1.0,
            style: 0,
            seed: 0,
            age: 0.0,
        }
    }
}

/// The authored settings of a stateless particle field; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldSettings {
    /// Whether the effect is a field.
    pub enabled: bool,
    /// Size of the box the particles fill.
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
    /// Share of the box over which particles fade at its edge.
    pub edge_fade: f32,
    /// Distance from the camera where the near fade starts.
    pub near_fade_start: f32,
    /// Distance from the camera where the near fade ends.
    pub near_fade_end: f32,
    /// Smallest on-screen width in pixels.
    pub minimum_pixels: f32,
    /// What a particle does at cover.
    pub cover: ParticleFieldCover,
    /// Share of particles that make impacts.
    pub impact_ratio: f32,
}

impl Default for FieldSettings {
    /// Returns the defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            extents: Vec3::new(40.0, 32.0, 40.0),
            density: 1.0,
            velocity: Vec3::new(0.0, -9.0, 0.0),
            speed_random: 0.15,
            size_random: 0.0,
            sway: Vec3::ZERO,
            sway_frequency: 1.0,
            twinkle: 0.0,
            twinkle_rate: 1.0,
            alpha: 1.0,
            edge_fade: 0.3,
            near_fade_start: 0.3,
            near_fade_end: 1.2,
            minimum_pixels: 1.4,
            cover: ParticleFieldCover::Stop,
            impact_ratio: 0.1,
        }
    }
}

/// Carried motion of a particle field between steps; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldState {
    /// Integrated travel.
    pub travel: Vec3,
    /// Integrated wind drift.
    pub drift: Vec3,
    /// Sway, swirl and twinkle phases.
    pub phase: Vec3,
    /// Seconds since the field started, wrapped.
    pub clock: f32,
}

/// A burst of sub particles spawned where a field particle lands; laid out as
/// `RenderParticleImpact`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleImpact {
    /// How many bursts to show.
    pub count: u32,
    /// The appearance of a burst.
    pub style: ParticleStyle,
    /// Seconds a burst lives.
    pub lifetime: f32,
    /// Base size in metres.
    pub size: f32,
    /// Smallest scale of a burst.
    pub scale_minimum: f32,
    /// Largest scale of a burst.
    pub scale_maximum: f32,
    /// Colour over life.
    pub color: [Color; PARTICLE_IMPACT_SAMPLES],
    /// Opacity over life.
    pub alpha: [f32; PARTICLE_IMPACT_SAMPLES],
    /// Scale over life.
    pub scale: [f32; PARTICLE_IMPACT_SAMPLES],
}

impl Default for ParticleImpact {
    /// Returns no bursts.
    fn default() -> Self {
        Self {
            count: 0,
            style: ParticleStyle::default(),
            lifetime: 0.0,
            size: 0.0,
            scale_minimum: 1.0,
            scale_maximum: 1.0,
            color: [Color::WHITE; PARTICLE_IMPACT_SAMPLES],
            alpha: [0.0; PARTICLE_IMPACT_SAMPLES],
            scale: [0.0; PARTICLE_IMPACT_SAMPLES],
        }
    }
}

/// A stateless field of particles around a centre; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleField {
    /// The authored field settings.
    pub field: FieldSettings,
    /// The appearance of the particles.
    pub style: ParticleStyle,
    /// Centre of the box.
    pub center: Vec3,
    /// Wind the particles drift with.
    pub wind: Vec3,
    /// The effect's colour times the emitter's tint.
    pub color: Color,
    /// Seed of the particle streams.
    pub seed: u32,
    /// How many particles the field holds.
    pub count: u32,
    /// The carried motion of the field.
    pub state: FieldState,
    /// The initial colour ramp.
    pub palette: [Color; PARTICLE_FIELD_RAMP_SAMPLES],
    /// The opacity of the initial colour ramp.
    pub palette_alpha: [f32; PARTICLE_FIELD_RAMP_SAMPLES],
    /// The bursts where particles land.
    pub impact: ParticleImpact,
}

impl Default for ParticleField {
    /// Returns an empty field.
    fn default() -> Self {
        Self {
            field: FieldSettings::default(),
            style: ParticleStyle::default(),
            center: Vec3::ZERO,
            wind: Vec3::ZERO,
            color: Color::WHITE,
            seed: 0,
            count: 0,
            state: FieldState::default(),
            palette: [Color::WHITE; PARTICLE_FIELD_RAMP_SAMPLES],
            palette_alpha: [0.0; PARTICLE_FIELD_RAMP_SAMPLES],
            impact: ParticleImpact::default(),
        }
    }
}

/// One piece of foliage: a blade of grass, a stem, a petal or a leaf. It is a
/// box standing on its base that may narrow towards its top, lean to a side
/// and shade from one colour at its base to another at its tip, and the wind
/// bends it; laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoliageBlade {
    /// World position of the centre of the box's base.
    pub position: Vec3,
    /// Side of the base along X and Z in metres.
    pub width: f32,
    /// Linear albedo at the base.
    pub color: Color,
    /// Height of the box in metres.
    pub height: f32,
    /// Linear albedo at the tip.
    pub tip_color: Color,
    /// Side of the top as a share of the side of the base: one is a straight
    /// box, zero comes to a point.
    pub taper: f32,
    /// Metres the top stands off the base along X at rest.
    pub lean_x: f32,
    /// Metres the top stands off the base along Z at rest.
    pub lean_z: f32,
    /// Metres between the root the plant bends about and the base of this
    /// box: zero for a blade standing on the ground, the height of the stem
    /// for a flower head on top of it.
    pub lift: f32,
    /// How far the wind moves the box: zero stands rigid, one is soft grass.
    pub sway: f32,
    /// Surface roughness.
    pub roughness: f32,
    /// Emissive intensity.
    pub emissive: f32,
}

impl Default for FoliageBlade {
    /// Returns an upright green blade 30 cm tall, 3 cm wide at its base and
    /// half that at its lighter tip, at the origin.
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            width: 0.03,
            color: Color::new(0.08, 0.2, 0.04),
            height: 0.3,
            tip_color: Color::new(0.24, 0.44, 0.1),
            taper: 0.5,
            lean_x: 0.0,
            lean_z: 0.0,
            lift: 0.0,
            sway: 1.0,
            roughness: 0.9,
            emissive: 0.0,
        }
    }
}

/// Identity of a foliage patch across frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FoliageKey {
    /// Slot index.
    pub index: u32,
    /// Generation of the slot.
    pub generation: u32,
}

/// A patch of foliage borrowed for one frame.
#[derive(Clone, Copy, Debug)]
pub struct FoliagePatch<'a> {
    /// Which patch it is.
    pub key: FoliageKey,
    /// Changes when the blades do.
    pub version: u64,
    /// The blades, in the order they are thinned from the end with distance.
    pub blades: &'a [FoliageBlade],
    /// Minimum corner of the box around the blades at rest.
    pub low: Vec3,
    /// Maximum corner of the box around the blades at rest.
    pub high: Vec3,
}

/// How foliage is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoliageSettings {
    /// Whether foliage is drawn at all.
    pub enabled: bool,
    /// Metres from the camera beyond which no foliage is drawn.
    pub distance: f32,
    /// Metres from the camera within which every blade is drawn at its own
    /// width; beyond it fewer blades are drawn, each wider.
    pub detail_distance: f32,
    /// The most a far blade is widened by, which is also the least share of
    /// a far patch's blades that is drawn, as one over it.
    pub widen_limit: f32,
    /// Scales how far the wind bends every blade.
    pub sway: f32,
    /// Scales the small restless motion blades keep in still air.
    pub flutter: f32,
    /// Height, in metres, of the steps a blade's colour changes in from its
    /// base to its tip, each a shade of its own, so a blade reads as a stack
    /// of small voxels; zero shades it smoothly.
    pub step: f32,
}

impl Default for FoliageSettings {
    /// Returns the defaults: drawn out to 60 m, in full within 10 m, and
    /// thinned to no less than a sixth.
    fn default() -> Self {
        Self {
            enabled: true,
            distance: 60.0,
            detail_distance: 10.0,
            widen_limit: 6.0,
            sway: 1.0,
            flutter: 1.0,
            step: 0.025,
        }
    }
}

impl FoliageSettings {
    /// Largest draw distance in metres.
    pub const MAX_DISTANCE: f32 = 1000.0;
    /// Largest widening of a far blade.
    pub const MAX_WIDEN: f32 = 32.0;

    /// Sets the draw distance, clamped to 1 m through the largest distance.
    pub fn set_distance(&mut self, meters: f32) {
        self.distance = meters.clamp(1.0, Self::MAX_DISTANCE);
    }

    /// Sets the distance within which every blade is drawn, clamped to half
    /// a metre through the largest distance.
    pub fn set_detail_distance(&mut self, meters: f32) {
        self.detail_distance = meters.clamp(0.5, Self::MAX_DISTANCE);
    }

    /// Sets the most a far blade is widened by, clamped to one through the
    /// largest widening.
    pub fn set_widen_limit(&mut self, limit: f32) {
        self.widen_limit = limit.clamp(1.0, Self::MAX_WIDEN);
    }

    /// Sets the wind response, kept from going negative.
    pub fn set_sway(&mut self, sway: f32) {
        self.sway = sway.max(0.0);
    }

    /// Sets the height of a blade's colour steps, kept from going negative;
    /// zero shades blades smoothly.
    pub fn set_step(&mut self, meters: f32) {
        self.step = meters.max(0.0);
    }

    /// Sets the still air motion, kept from going negative.
    pub fn set_flutter(&mut self, flutter: f32) {
        self.flutter = flutter.max(0.0);
    }

    /// The share of a patch's blades drawn when its nearest point is `away`
    /// metres from the camera: all of them within the detail distance, then
    /// fewer in proportion to the distance, down to one over the widening
    /// limit, and none past the draw distance.
    pub fn drawn_share(&self, away: f32) -> f32 {
        if !self.enabled || away >= self.distance {
            return 0.0;
        }
        let least = 1.0 / self.widen_limit.max(1.0);
        (self.detail_distance / away.max(1e-3)).clamp(least, 1.0)
    }
}

/// One column of water: laid out with a fixed field order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterCell {
    /// World height of the water surface over the cell.
    pub surface: f32,
    /// Metres of water between the bed and the surface; none at or below zero.
    pub depth: f32,
    /// Speed of the water along X in metres per second.
    pub velocity_x: f32,
    /// Speed of the water along Z in metres per second.
    pub velocity_z: f32,
}

/// A rectangle of water columns borrowed for one frame.
#[derive(Clone, Copy, Debug)]
pub struct WaterPatch<'a> {
    /// Which patch it is, the same from frame to frame.
    pub key: u32,
    /// Changes when the cells or the placement do.
    pub version: u64,
    /// World X and Z of the centre of the first cell.
    pub origin: [f32; 2],
    /// Side of a cell in metres.
    pub cell: f32,
    /// Cells along X and along Z.
    pub dims: [u32; 2],
    /// The cells, X fastest.
    pub cells: &'a [WaterCell],
}

/// How water looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterSettings {
    /// Whether water is drawn at all.
    pub enabled: bool,
    /// How much of each colour a metre of water takes out of the light that
    /// passes through it.
    pub absorption: Color,
    /// The colour deep water scatters back.
    pub scatter: Color,
    /// Scales the small ripples on the surface.
    pub ripples: f32,
    /// Scales the foam on shallow and fast water.
    pub foam: f32,
}

impl Default for WaterSettings {
    /// Returns clear, slightly green fresh water with ripples and foam.
    fn default() -> Self {
        Self {
            enabled: true,
            absorption: Color::new(0.5, 0.2, 0.17),
            scatter: Color::new(0.012, 0.04, 0.042),
            ripples: 1.0,
            foam: 1.0,
        }
    }
}

/// Per-frame snapshot of everything the world renderer draws.
#[derive(Clone, Debug, Default)]
pub struct RenderFrame<'a> {
    /// The current camera, when there is one.
    pub camera: Option<Camera>,
    /// Placement and dimensions of the world cell volume.
    pub world_volume: WorldVolume,
    /// The lights.
    pub lights: Vec<Light>,
    /// Sky, ambient, fog, cloud, exposure and post-processing settings.
    pub environment: Environment<'a>,
    /// Wind, surface weather and lightning.
    pub weather: Weather,
    /// The voxel grids.
    pub grids: Vec<Grid<'a>>,
    /// The styles particles refer to by index.
    pub particle_styles: Vec<ParticleStyle>,
    /// The simulated particles.
    pub particles: &'a [Particle],
    /// The stateless particle fields.
    pub particle_fields: Vec<ParticleField>,
    /// The foliage patches.
    pub foliage: Vec<FoliagePatch<'a>>,
    /// How foliage is drawn.
    pub foliage_settings: FoliageSettings,
    /// The water patches; where two overlap, the one with the smaller cells
    /// is drawn.
    pub water: Vec<WaterPatch<'a>>,
    /// How water looks.
    pub water_settings: WaterSettings,
    /// Size the frame is rendered at.
    pub extent: Extent,
    /// Seconds since the previous frame.
    pub delta_seconds: f32,
}

const _: () = assert!(size_of::<Material>() == 48);
const _: () = assert!(size_of::<Particle>() == 60);
const _: () = assert!(size_of::<Camera>() == 128);
const _: () = assert!(size_of::<Light>() == 80);
const _: () = assert!(size_of::<ParticleStyle>() == 48);
const _: () = assert!(size_of::<FieldSettings>() == 92);
const _: () = assert!(size_of::<FieldState>() == 40);
const _: () = assert!(size_of::<ParticleImpact>() == 228);
const _: () = assert!(size_of::<ParticleField>() == 708);
const _: () = assert!(size_of::<FoliageBlade>() == 72);
const _: () = assert!(size_of::<WaterCell>() == 16);
