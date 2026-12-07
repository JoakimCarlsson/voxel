//! The settings a scene file carries beside its entities: environment,
//! acoustics, physics and destruction, with the defaults of the engine.

use crate::guid::Guid;
use crate::json::Value;
use crate::property::Color;
use crate::property_json::{guid_text, read_color, read_guid, read_vec3, write_color, write_vec3};
use voxel_math::Vec3;

/// How the background is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum BackgroundMode {
    /// A flat colour.
    #[default]
    Color = 0,
    /// The sky.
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

/// How scene light maps to display colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Tonemapper {
    /// No curve.
    Linear = 0,
    /// The ACES curve.
    Aces = 1,
    /// One minus the exponential of the negated colour.
    #[default]
    Exponential = 2,
}

/// How the sky is shaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum SkyModel {
    /// Three colours blended by elevation.
    #[default]
    Gradient = 0,
    /// A physical atmosphere.
    Physical = 1,
}

/// How exposure is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ExposureMode {
    /// A fixed value.
    #[default]
    Manual = 0,
    /// Adapted to the scene.
    Auto = 1,
}

/// Height fog.
#[derive(Clone, Debug, PartialEq)]
pub struct Fog {
    /// Whether fog is drawn.
    pub enabled: bool,
    /// The fog colour.
    pub color: Color,
    /// The density.
    pub density: f32,
    /// The height of the fog layer.
    pub height: f32,
    /// How fast density falls with height.
    pub falloff: f32,
    /// The scattering anisotropy.
    pub anisotropy: f32,
    /// The distance fog reaches full strength.
    pub distance: f32,
    /// The share of ambient light the fog receives.
    pub ambient: f32,
}

impl Default for Fog {
    /// Disabled fog with the engine's default look.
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

/// The parameters of the physical sky.
#[derive(Clone, Debug, PartialEq)]
pub struct Atmosphere {
    /// The planet radius in metres.
    pub planet_radius: f32,
    /// The atmosphere height in metres.
    pub height: f32,
    /// The Rayleigh scattering colour.
    pub rayleigh: Color,
    /// The Rayleigh scale height.
    pub rayleigh_height: f32,
    /// The Mie scale height.
    pub mie_height: f32,
    /// The Mie anisotropy.
    pub mie_anisotropy: f32,
    /// The ozone strength.
    pub ozone: f32,
}

impl Default for Atmosphere {
    /// An Earth-like atmosphere.
    fn default() -> Self {
        Self {
            planet_radius: 6_360_000.0,
            height: 100_000.0,
            rayleigh: Color::new(1.0, 1.0, 1.0),
            rayleigh_height: 8000.0,
            mie_height: 1200.0,
            mie_anisotropy: 0.8,
            ozone: 1.0,
        }
    }
}

/// Volumetric clouds.
#[derive(Clone, Debug, PartialEq)]
pub struct Clouds {
    /// Whether clouds are drawn.
    pub enabled: bool,
    /// The coverage.
    pub coverage: f32,
    /// The density.
    pub density: f32,
    /// The cloud type blend.
    pub kind: f32,
    /// The altitude of the cloud base.
    pub bottom: f32,
    /// The layer thickness.
    pub thickness: f32,
    /// The erosion strength.
    pub erosion: f32,
    /// The wind velocity.
    pub wind: Vec3,
    /// The shadow strength.
    pub shadow: f32,
    /// The scale of the shape noise.
    pub shape_scale: f32,
    /// The scale of the detail noise.
    pub detail_scale: f32,
    /// The scale of the weather map.
    pub weather_scale: f32,
    /// The extinction.
    pub extinction: f32,
    /// The forward scattering.
    pub forward_scattering: f32,
    /// The back scattering.
    pub back_scattering: f32,
    /// The weight of back scattering.
    pub back_weight: f32,
    /// The sun light scale.
    pub sun_scale: f32,
    /// The ambient light scale.
    pub ambient_scale: f32,
    /// How far ambient light dims inside clouds.
    pub ambient_dimming: f32,
    /// The extent of the shadow map.
    pub shadow_extent: f32,
}

impl Default for Clouds {
    /// Disabled clouds with the engine's default look.
    fn default() -> Self {
        Self {
            enabled: false,
            coverage: 0.45,
            density: 1.0,
            kind: 0.75,
            bottom: 1500.0,
            thickness: 2500.0,
            erosion: 1.0,
            wind: Vec3::new(36.0, 1.5, 12.0),
            shadow: 1.0,
            shape_scale: 6000.0,
            detail_scale: 1500.0,
            weather_scale: 40_000.0,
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

/// Automatic exposure.
#[derive(Clone, Debug, PartialEq)]
pub struct AutoExposure {
    /// The least exposure.
    pub minimum: f32,
    /// The greatest exposure.
    pub maximum: f32,
    /// The adaptation speed.
    pub speed: f32,
    /// The brightness the metered brightness of the image is brought to.
    pub key: f32,
}

impl Default for AutoExposure {
    /// The engine's default adaptation.
    fn default() -> Self {
        Self {
            minimum: 1.0,
            maximum: 5.0,
            speed: 3.0,
            key: 0.5,
        }
    }
}

/// Depth of field.
#[derive(Clone, Debug, PartialEq)]
pub struct DepthOfField {
    /// Whether depth of field is drawn.
    pub enabled: bool,
    /// Whether the focus follows what the middle of the view sees.
    pub auto_focus: bool,
    /// The focus distance in metres when the focus is manual.
    pub focus_distance: f32,
    /// The lens aperture in metres.
    pub aperture: f32,
    /// The largest blur radius in pixels.
    pub max_radius: f32,
}

impl Default for DepthOfField {
    /// Disabled depth of field focused automatically.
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

/// Motion blur.
#[derive(Clone, Debug, PartialEq)]
pub struct MotionBlur {
    /// Whether motion blur is drawn.
    pub enabled: bool,
    /// The share of a frame the shutter stays open.
    pub shutter: f32,
}

impl Default for MotionBlur {
    /// Disabled motion blur with a half frame shutter.
    fn default() -> Self {
        Self {
            enabled: false,
            shutter: 0.5,
        }
    }
}

/// The authored environment of a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentSettings {
    /// How the background is drawn.
    pub background_mode: BackgroundMode,
    /// The background colour.
    pub background: Color,
    /// How the sky is shaded.
    pub sky_model: SkyModel,
    /// The sky colour at the zenith.
    pub sky_top: Color,
    /// The sky colour at the horizon.
    pub sky_horizon: Color,
    /// The colour below the horizon.
    pub sky_ground: Color,
    /// The sky brightness.
    pub sky_energy: f32,
    /// The sky haze.
    pub sky_haze: f32,
    /// The brightness of the stars.
    pub star_energy: f32,
    /// The axis the stars turn around.
    pub star_axis: Vec3,
    /// The rotation of the stars in degrees.
    pub star_rotation: f32,
    /// Where ambient light comes from.
    pub ambient_source: AmbientSource,
    /// The ambient colour.
    pub ambient: Color,
    /// The ambient brightness.
    pub ambient_energy: f32,
    /// Whether ambient occlusion is on.
    pub ambient_occlusion: bool,
    /// The ambient occlusion distance.
    pub ambient_occlusion_distance: f32,
    /// The ambient occlusion intensity.
    pub ambient_occlusion_intensity: f32,
    /// Whether soft shadows are on.
    pub soft_shadows_enabled: bool,
    /// The shadow softness.
    pub shadow_softness: f32,
    /// Whether temporal anti-aliasing is on.
    pub taa_enabled: bool,
    /// The weight of the temporal history.
    pub taa_history_weight: f32,
    /// Whether bloom is on.
    pub bloom_enabled: bool,
    /// The bloom threshold.
    pub bloom_threshold: f32,
    /// The bloom intensity.
    pub bloom_intensity: f32,
    /// The manual exposure.
    pub exposure: f32,
    /// How exposure is chosen.
    pub exposure_mode: ExposureMode,
    /// The automatic exposure parameters.
    pub auto_exposure: AutoExposure,
    /// The tonemapper.
    pub tonemapper: Tonemapper,
    /// How much of its colour the image keeps, from grey at zero.
    pub saturation: f32,
    /// The colour the exposed image is multiplied by.
    pub color_balance: Color,
    /// The scale of the display gamma; below one darkens the midtones.
    pub gamma: f32,
    /// The depth of field.
    pub depth_of_field: DepthOfField,
    /// The motion blur.
    pub motion_blur: MotionBlur,
    /// The fog.
    pub fog: Fog,
    /// The clouds.
    pub clouds: Clouds,
    /// The atmosphere.
    pub atmosphere: Atmosphere,
}

impl Default for EnvironmentSettings {
    /// The engine's default environment.
    fn default() -> Self {
        Self {
            background_mode: BackgroundMode::Color,
            background: Color::new(0.018, 0.024, 0.035),
            sky_model: SkyModel::Gradient,
            sky_top: Color::new(0.25, 0.45, 0.85),
            sky_horizon: Color::new(0.65, 0.75, 0.90),
            sky_ground: Color::new(0.20, 0.18, 0.16),
            sky_energy: 1.0,
            sky_haze: 1.0,
            star_energy: 0.0,
            star_axis: Vec3::new(1.0, 0.0, 0.0),
            star_rotation: 0.0,
            ambient_source: AmbientSource::Sky,
            ambient: Color::new(0.35, 0.38, 0.45),
            ambient_energy: 1.0,
            ambient_occlusion: true,
            ambient_occlusion_distance: 2.4,
            ambient_occlusion_intensity: 1.0,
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
            color_balance: Color::new(1.0, 1.0, 1.0),
            gamma: 1.0,
            depth_of_field: DepthOfField::default(),
            motion_blur: MotionBlur::default(),
            fog: Fog::default(),
            clouds: Clouds::default(),
            atmosphere: Atmosphere::default(),
        }
    }
}

/// The scene-wide acoustics.
#[derive(Clone, Debug, PartialEq)]
pub struct Acoustics {
    /// How much sound is sent to the reverb.
    pub reverb_send: f32,
    /// The reverb decay time in seconds.
    pub reverb_decay: f32,
    /// The reverb damping.
    pub reverb_damping: f32,
    /// The damping of high frequencies.
    pub high_frequency_damping: f32,
    /// The gain of ambient sources.
    pub ambient_gain: f32,
}

impl Default for Acoustics {
    /// Dry acoustics.
    fn default() -> Self {
        Self {
            reverb_send: 0.0,
            reverb_decay: 1.2,
            reverb_damping: 0.5,
            high_frequency_damping: 0.0,
            ambient_gain: 1.0,
        }
    }
}

/// The authored physics parameters; the runtime tuning the file does not hold
/// stays with the settings object.
#[derive(Clone, Debug, PartialEq)]
pub struct PhysicsSettings {
    /// The gravity.
    pub gravity: Vec3,
    /// The fixed step in seconds.
    pub fixed_step_seconds: f32,
    /// The solver substeps.
    pub substeps: u32,
    /// The most fixed steps per frame.
    pub max_steps_per_frame: u32,
    /// The contact stiffness.
    pub contact_hertz: f32,
    /// The contact damping ratio.
    pub contact_damping_ratio: f32,
    /// The speed overlaps are pushed out at.
    pub contact_push_out_speed: f32,
    /// The speed below which contacts do not bounce.
    pub restitution_threshold: f32,
    /// The overlap tolerated.
    pub linear_slop: f32,
    /// The speed under which a body may sleep.
    pub sleep_velocity_threshold: f32,
    /// The angular speed under which a body may sleep.
    pub sleep_angular_velocity_threshold: f32,
    /// The time at rest before sleeping.
    pub time_to_sleep: f32,
    /// Whether bodies sleep.
    pub sleeping_enabled: bool,
    /// Whether continuous collision is on.
    pub continuous_enabled: bool,
}

impl Default for PhysicsSettings {
    /// The engine's default physics.
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            fixed_step_seconds: 1.0 / 60.0,
            substeps: 4,
            max_steps_per_frame: 2,
            contact_hertz: 30.0,
            contact_damping_ratio: 10.0,
            contact_push_out_speed: 3.0,
            restitution_threshold: 1.0,
            linear_slop: 0.005,
            sleep_velocity_threshold: 0.05,
            sleep_angular_velocity_threshold: 0.05,
            time_to_sleep: 0.5,
            sleeping_enabled: true,
            continuous_enabled: true,
        }
    }
}

/// The authored destruction parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct DestructionSettings {
    /// Whether impacts destroy voxels.
    pub enabled: bool,
    /// The impact speed below which nothing breaks.
    pub minimum_impact_speed: f32,
    /// How fast stress falls off with distance.
    pub stress_falloff_radius: f32,
    /// The largest radius a single impact damages.
    pub maximum_damage_radius: f32,
}

impl Default for DestructionSettings {
    /// The engine's default destruction.
    fn default() -> Self {
        Self {
            enabled: true,
            minimum_impact_speed: 2.0,
            stress_falloff_radius: 0.15,
            maximum_damage_radius: 0.4,
        }
    }
}

/// Everything a scene file stores beside its entities.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneSettings {
    /// The environment.
    pub environment: EnvironmentSettings,
    /// The acoustics.
    pub acoustics: Acoustics,
    /// The physics.
    pub physics: PhysicsSettings,
    /// The destruction.
    pub destruction: DestructionSettings,
    /// The camera the game starts through.
    pub starting_camera: Guid,
}

/// Writes a float member.
fn number(value: f32) -> Value {
    Value::Number(f64::from(value))
}

/// Reads a float member with a fallback.
fn float(source: &Value, key: &str, fallback: f32) -> f32 {
    source.number_or(key, f64::from(fallback)) as f32
}

/// Reads a count member with a fallback.
fn count(source: &Value, key: &str, fallback: u32) -> u32 {
    source.number_or(key, f64::from(fallback)) as u32
}

/// Reads a colour member only when it is present.
fn present_color(source: &Value, key: &str, slot: &mut Color) -> Result<(), String> {
    if let Some(found) = source.find(key) {
        *slot = read_color(Some(found))?;
    }
    Ok(())
}

/// Reads a vector member only when it is present.
fn present_vec3(source: &Value, key: &str, slot: &mut Vec3) -> Result<(), String> {
    if let Some(found) = source.find(key) {
        *slot = read_vec3(Some(found))?;
    }
    Ok(())
}

/// Writes auto exposure.
fn write_auto_exposure(settings: &AutoExposure) -> Value {
    let mut result = Value::object();
    result.set("minimum", number(settings.minimum));
    result.set("maximum", number(settings.maximum));
    result.set("speed", number(settings.speed));
    result.set("key", number(settings.key));
    result
}

/// Reads auto exposure, absent fields staying at their defaults.
fn read_auto_exposure(source: Option<&Value>) -> AutoExposure {
    let mut settings = AutoExposure::default();
    let Some(source) = source else {
        return settings;
    };
    settings.minimum = float(source, "minimum", settings.minimum);
    settings.maximum = float(source, "maximum", settings.maximum);
    settings.speed = float(source, "speed", settings.speed);
    settings.key = float(source, "key", settings.key);
    settings
}

/// Writes depth of field.
fn write_depth_of_field(settings: &DepthOfField) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(settings.enabled));
    result.set("auto_focus", Value::Bool(settings.auto_focus));
    result.set("focus_distance", number(settings.focus_distance));
    result.set("aperture", number(settings.aperture));
    result.set("max_radius", number(settings.max_radius));
    result
}

/// Reads depth of field, absent fields staying at their defaults.
fn read_depth_of_field(source: Option<&Value>) -> DepthOfField {
    let mut settings = DepthOfField::default();
    let Some(source) = source else {
        return settings;
    };
    settings.enabled = source.bool_or("enabled", settings.enabled);
    settings.auto_focus = source.bool_or("auto_focus", settings.auto_focus);
    settings.focus_distance = float(source, "focus_distance", settings.focus_distance);
    settings.aperture = float(source, "aperture", settings.aperture);
    settings.max_radius = float(source, "max_radius", settings.max_radius);
    settings
}

/// Writes motion blur.
fn write_motion_blur(settings: &MotionBlur) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(settings.enabled));
    result.set("shutter", number(settings.shutter));
    result
}

/// Reads motion blur, absent fields staying at their defaults.
fn read_motion_blur(source: Option<&Value>) -> MotionBlur {
    let mut settings = MotionBlur::default();
    let Some(source) = source else {
        return settings;
    };
    settings.enabled = source.bool_or("enabled", settings.enabled);
    settings.shutter = float(source, "shutter", settings.shutter);
    settings
}

/// Writes fog.
fn write_fog(fog: &Fog) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(fog.enabled));
    result.set("color", write_color(fog.color));
    result.set("density", number(fog.density));
    result.set("height", number(fog.height));
    result.set("falloff", number(fog.falloff));
    result.set("anisotropy", number(fog.anisotropy));
    result.set("distance", number(fog.distance));
    result.set("ambient", number(fog.ambient));
    result
}

/// Reads fog, absent fields staying at their defaults.
fn read_fog(source: Option<&Value>) -> Result<Fog, String> {
    let mut fog = Fog::default();
    let Some(source) = source else {
        return Ok(fog);
    };
    fog.enabled = source.bool_or("enabled", false);
    present_color(source, "color", &mut fog.color)?;
    fog.density = float(source, "density", fog.density);
    fog.height = float(source, "height", fog.height);
    fog.falloff = float(source, "falloff", fog.falloff);
    fog.anisotropy = float(source, "anisotropy", fog.anisotropy);
    fog.distance = float(source, "distance", fog.distance);
    fog.ambient = float(source, "ambient", fog.ambient);
    Ok(fog)
}

/// Writes clouds.
fn write_clouds(clouds: &Clouds) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(clouds.enabled));
    result.set("coverage", number(clouds.coverage));
    result.set("density", number(clouds.density));
    result.set("type", number(clouds.kind));
    result.set("bottom", number(clouds.bottom));
    result.set("thickness", number(clouds.thickness));
    result.set("erosion", number(clouds.erosion));
    result.set("wind", write_vec3(clouds.wind));
    result.set("shadow", number(clouds.shadow));
    result.set("shape_scale", number(clouds.shape_scale));
    result.set("detail_scale", number(clouds.detail_scale));
    result.set("weather_scale", number(clouds.weather_scale));
    result.set("extinction", number(clouds.extinction));
    result.set("forward_scattering", number(clouds.forward_scattering));
    result.set("back_scattering", number(clouds.back_scattering));
    result.set("back_weight", number(clouds.back_weight));
    result.set("sun_scale", number(clouds.sun_scale));
    result.set("ambient_scale", number(clouds.ambient_scale));
    result.set("ambient_dimming", number(clouds.ambient_dimming));
    result.set("shadow_extent", number(clouds.shadow_extent));
    result
}

/// Reads clouds, absent fields staying at their defaults.
fn read_clouds(source: Option<&Value>) -> Result<Clouds, String> {
    let mut clouds = Clouds::default();
    let Some(source) = source else {
        return Ok(clouds);
    };
    clouds.enabled = source.bool_or("enabled", false);
    clouds.coverage = float(source, "coverage", clouds.coverage);
    clouds.density = float(source, "density", clouds.density);
    clouds.kind = float(source, "type", clouds.kind);
    clouds.bottom = float(source, "bottom", clouds.bottom);
    clouds.thickness = float(source, "thickness", clouds.thickness);
    clouds.erosion = float(source, "erosion", clouds.erosion);
    present_vec3(source, "wind", &mut clouds.wind)?;
    clouds.shadow = float(source, "shadow", clouds.shadow);
    clouds.shape_scale = float(source, "shape_scale", clouds.shape_scale);
    clouds.detail_scale = float(source, "detail_scale", clouds.detail_scale);
    clouds.weather_scale = float(source, "weather_scale", clouds.weather_scale);
    clouds.extinction = float(source, "extinction", clouds.extinction);
    clouds.forward_scattering = float(source, "forward_scattering", clouds.forward_scattering);
    clouds.back_scattering = float(source, "back_scattering", clouds.back_scattering);
    clouds.back_weight = float(source, "back_weight", clouds.back_weight);
    clouds.sun_scale = float(source, "sun_scale", clouds.sun_scale);
    clouds.ambient_scale = float(source, "ambient_scale", clouds.ambient_scale);
    clouds.ambient_dimming = float(source, "ambient_dimming", clouds.ambient_dimming);
    clouds.shadow_extent = float(source, "shadow_extent", clouds.shadow_extent);
    Ok(clouds)
}

/// Writes the atmosphere.
fn write_atmosphere(atmosphere: &Atmosphere) -> Value {
    let mut result = Value::object();
    result.set("planet_radius", number(atmosphere.planet_radius));
    result.set("height", number(atmosphere.height));
    result.set("rayleigh", write_color(atmosphere.rayleigh));
    result.set("rayleigh_height", number(atmosphere.rayleigh_height));
    result.set("mie_height", number(atmosphere.mie_height));
    result.set("mie_anisotropy", number(atmosphere.mie_anisotropy));
    result.set("ozone", number(atmosphere.ozone));
    result
}

/// Reads the atmosphere, absent fields staying at their defaults.
fn read_atmosphere(source: Option<&Value>) -> Result<Atmosphere, String> {
    let mut atmosphere = Atmosphere::default();
    let Some(source) = source else {
        return Ok(atmosphere);
    };
    atmosphere.planet_radius = float(source, "planet_radius", atmosphere.planet_radius);
    atmosphere.height = float(source, "height", atmosphere.height);
    present_color(source, "rayleigh", &mut atmosphere.rayleigh)?;
    atmosphere.rayleigh_height = float(source, "rayleigh_height", atmosphere.rayleigh_height);
    atmosphere.mie_height = float(source, "mie_height", atmosphere.mie_height);
    atmosphere.mie_anisotropy = float(source, "mie_anisotropy", atmosphere.mie_anisotropy);
    atmosphere.ozone = float(source, "ozone", atmosphere.ozone);
    Ok(atmosphere)
}

/// Writes the environment.
pub fn write_environment(settings: &EnvironmentSettings) -> Value {
    let mut result = Value::object();
    result.set(
        "background_mode",
        Value::text(match settings.background_mode {
            BackgroundMode::Sky => "sky",
            BackgroundMode::Color => "color",
        }),
    );
    result.set("background", write_color(settings.background));
    result.set(
        "sky_model",
        Value::text(match settings.sky_model {
            SkyModel::Physical => "physical",
            SkyModel::Gradient => "gradient",
        }),
    );
    result.set("sky_top", write_color(settings.sky_top));
    result.set("sky_horizon", write_color(settings.sky_horizon));
    result.set("sky_ground", write_color(settings.sky_ground));
    result.set("sky_energy", number(settings.sky_energy));
    result.set("sky_haze", number(settings.sky_haze));
    result.set("star_energy", number(settings.star_energy));
    result.set("star_axis", write_vec3(settings.star_axis));
    result.set("star_rotation", number(settings.star_rotation));
    result.set(
        "ambient_source",
        Value::text(match settings.ambient_source {
            AmbientSource::Sky => "sky",
            AmbientSource::Color => "color",
        }),
    );
    result.set("ambient", write_color(settings.ambient));
    result.set("ambient_energy", number(settings.ambient_energy));
    result.set("ambient_occlusion", Value::Bool(settings.ambient_occlusion));
    result.set(
        "ambient_occlusion_distance",
        number(settings.ambient_occlusion_distance),
    );
    result.set(
        "ambient_occlusion_intensity",
        number(settings.ambient_occlusion_intensity),
    );
    result.set(
        "soft_shadows_enabled",
        Value::Bool(settings.soft_shadows_enabled),
    );
    result.set("shadow_softness", number(settings.shadow_softness));
    result.set("taa_enabled", Value::Bool(settings.taa_enabled));
    result.set("taa_history_weight", number(settings.taa_history_weight));
    result.set("bloom_enabled", Value::Bool(settings.bloom_enabled));
    result.set("bloom_threshold", number(settings.bloom_threshold));
    result.set("bloom_intensity", number(settings.bloom_intensity));
    result.set("exposure", number(settings.exposure));
    result.set(
        "exposure_mode",
        Value::text(match settings.exposure_mode {
            ExposureMode::Auto => "auto",
            ExposureMode::Manual => "manual",
        }),
    );
    result.set(
        "auto_exposure",
        write_auto_exposure(&settings.auto_exposure),
    );
    result.set(
        "tonemapper",
        Value::text(match settings.tonemapper {
            Tonemapper::Aces => "aces",
            Tonemapper::Linear => "linear",
            Tonemapper::Exponential => "exponential",
        }),
    );
    result.set("saturation", number(settings.saturation));
    result.set("color_balance", write_color(settings.color_balance));
    result.set("gamma", number(settings.gamma));
    result.set(
        "depth_of_field",
        write_depth_of_field(&settings.depth_of_field),
    );
    result.set("motion_blur", write_motion_blur(&settings.motion_blur));
    result.set("fog", write_fog(&settings.fog));
    result.set("clouds", write_clouds(&settings.clouds));
    result.set("atmosphere", write_atmosphere(&settings.atmosphere));
    result
}

/// Reads the environment; absent members take their documented defaults, and an
/// absent colour reads as black as it always has.
pub fn read_environment(source: Option<&Value>) -> Result<EnvironmentSettings, String> {
    let mut settings = EnvironmentSettings::default();
    let Some(source) = source else {
        return Ok(settings);
    };
    settings.background_mode = if source.string_or("background_mode", "color") == "sky" {
        BackgroundMode::Sky
    } else {
        BackgroundMode::Color
    };
    settings.background = read_color(source.find("background"))?;
    settings.sky_model = if source.string_or("sky_model", "gradient") == "physical" {
        SkyModel::Physical
    } else {
        SkyModel::Gradient
    };
    settings.sky_top = read_color(source.find("sky_top"))?;
    settings.sky_horizon = read_color(source.find("sky_horizon"))?;
    settings.sky_ground = read_color(source.find("sky_ground"))?;
    settings.sky_energy = source.number_or("sky_energy", 1.0) as f32;
    settings.sky_haze = source.number_or("sky_haze", 1.0) as f32;
    settings.star_energy = source.number_or("star_energy", 0.0) as f32;
    present_vec3(source, "star_axis", &mut settings.star_axis)?;
    settings.star_rotation = source.number_or("star_rotation", 0.0) as f32;
    settings.ambient_source = if source.string_or("ambient_source", "sky") == "color" {
        AmbientSource::Color
    } else {
        AmbientSource::Sky
    };
    settings.ambient = read_color(source.find("ambient"))?;
    settings.ambient_energy = source.number_or("ambient_energy", 1.0) as f32;
    settings.ambient_occlusion = source.bool_or("ambient_occlusion", true);
    settings.ambient_occlusion_distance =
        source.number_or("ambient_occlusion_distance", 2.4) as f32;
    settings.ambient_occlusion_intensity =
        source.number_or("ambient_occlusion_intensity", 1.0) as f32;
    settings.soft_shadows_enabled = source.bool_or("soft_shadows_enabled", true);
    settings.shadow_softness = source.number_or("shadow_softness", 1.0) as f32;
    settings.taa_enabled = source.bool_or("taa_enabled", true);
    settings.taa_history_weight = source.number_or("taa_history_weight", 0.92) as f32;
    settings.bloom_enabled = source.bool_or("bloom_enabled", true);
    settings.bloom_threshold = source.number_or("bloom_threshold", 1.0) as f32;
    settings.bloom_intensity = source.number_or("bloom_intensity", 0.08) as f32;
    settings.exposure = source.number_or("exposure", 1.0) as f32;
    settings.exposure_mode = if source.string_or("exposure_mode", "manual") == "auto" {
        ExposureMode::Auto
    } else {
        ExposureMode::Manual
    };
    settings.auto_exposure = read_auto_exposure(source.find("auto_exposure"));
    settings.tonemapper = match source.string_or("tonemapper", "exponential") {
        "linear" => Tonemapper::Linear,
        "aces" => Tonemapper::Aces,
        _ => Tonemapper::Exponential,
    };
    settings.saturation = source.number_or("saturation", 1.0) as f32;
    present_color(source, "color_balance", &mut settings.color_balance)?;
    settings.gamma = source.number_or("gamma", 1.0) as f32;
    settings.depth_of_field = read_depth_of_field(source.find("depth_of_field"));
    settings.motion_blur = read_motion_blur(source.find("motion_blur"));
    settings.fog = read_fog(source.find("fog"))?;
    settings.clouds = read_clouds(source.find("clouds"))?;
    settings.atmosphere = read_atmosphere(source.find("atmosphere"))?;
    Ok(settings)
}

/// Writes the acoustics.
pub(crate) fn write_acoustics(settings: &Acoustics) -> Value {
    let mut result = Value::object();
    result.set("reverb_send", number(settings.reverb_send));
    result.set("reverb_decay", number(settings.reverb_decay));
    result.set("reverb_damping", number(settings.reverb_damping));
    result.set(
        "high_frequency_damping",
        number(settings.high_frequency_damping),
    );
    result.set("ambient_gain", number(settings.ambient_gain));
    result
}

/// Reads the acoustics.
pub(crate) fn read_acoustics(source: Option<&Value>) -> Acoustics {
    let Some(source) = source else {
        return Acoustics::default();
    };
    Acoustics {
        reverb_send: source.number_or("reverb_send", 0.0) as f32,
        reverb_decay: source.number_or("reverb_decay", 1.2) as f32,
        reverb_damping: source.number_or("reverb_damping", 0.5) as f32,
        high_frequency_damping: source.number_or("high_frequency_damping", 0.0) as f32,
        ambient_gain: source.number_or("ambient_gain", 1.0) as f32,
    }
}

/// Writes the destruction settings.
pub(crate) fn write_destruction(settings: &DestructionSettings) -> Value {
    let mut result = Value::object();
    result.set("enabled", Value::Bool(settings.enabled));
    result.set(
        "minimum_impact_speed",
        number(settings.minimum_impact_speed),
    );
    result.set(
        "stress_falloff_radius",
        number(settings.stress_falloff_radius),
    );
    result.set(
        "maximum_damage_radius",
        number(settings.maximum_damage_radius),
    );
    result
}

/// Reads the destruction settings.
pub(crate) fn read_destruction(source: Option<&Value>) -> DestructionSettings {
    let Some(source) = source else {
        return DestructionSettings::default();
    };
    DestructionSettings {
        enabled: source.bool_or("enabled", true),
        minimum_impact_speed: source.number_or("minimum_impact_speed", 2.0) as f32,
        stress_falloff_radius: source.number_or("stress_falloff_radius", 0.15) as f32,
        maximum_damage_radius: source.number_or("maximum_damage_radius", 0.4) as f32,
    }
}

/// Writes the physics settings.
pub(crate) fn write_physics(settings: &PhysicsSettings) -> Value {
    let mut result = Value::object();
    result.set("gravity", write_vec3(settings.gravity));
    result.set("fixed_step_seconds", number(settings.fixed_step_seconds));
    result.set("substeps", Value::Number(f64::from(settings.substeps)));
    result.set(
        "max_steps_per_frame",
        Value::Number(f64::from(settings.max_steps_per_frame)),
    );
    result.set("contact_hertz", number(settings.contact_hertz));
    result.set(
        "contact_damping_ratio",
        number(settings.contact_damping_ratio),
    );
    result.set(
        "contact_push_out_speed",
        number(settings.contact_push_out_speed),
    );
    result.set(
        "restitution_threshold",
        number(settings.restitution_threshold),
    );
    result.set("linear_slop", number(settings.linear_slop));
    result.set("sleeping_enabled", Value::Bool(settings.sleeping_enabled));
    result.set(
        "sleep_velocity_threshold",
        number(settings.sleep_velocity_threshold),
    );
    result.set(
        "sleep_angular_velocity_threshold",
        number(settings.sleep_angular_velocity_threshold),
    );
    result.set("time_to_sleep", number(settings.time_to_sleep));
    result.set(
        "continuous_enabled",
        Value::Bool(settings.continuous_enabled),
    );
    result
}

/// Reads the physics settings, absent fields staying at their defaults.
pub(crate) fn read_physics(source: Option<&Value>) -> Result<PhysicsSettings, String> {
    let mut settings = PhysicsSettings::default();
    let Some(source) = source else {
        return Ok(settings);
    };
    present_vec3(source, "gravity", &mut settings.gravity)?;
    settings.fixed_step_seconds = float(source, "fixed_step_seconds", settings.fixed_step_seconds);
    settings.substeps = count(source, "substeps", settings.substeps);
    settings.max_steps_per_frame =
        count(source, "max_steps_per_frame", settings.max_steps_per_frame);
    settings.contact_hertz = float(source, "contact_hertz", settings.contact_hertz);
    settings.contact_damping_ratio = float(
        source,
        "contact_damping_ratio",
        settings.contact_damping_ratio,
    );
    settings.contact_push_out_speed = float(
        source,
        "contact_push_out_speed",
        settings.contact_push_out_speed,
    );
    settings.restitution_threshold = float(
        source,
        "restitution_threshold",
        settings.restitution_threshold,
    );
    settings.linear_slop = float(source, "linear_slop", settings.linear_slop);
    settings.sleeping_enabled = source.bool_or("sleeping_enabled", settings.sleeping_enabled);
    settings.sleep_velocity_threshold = float(
        source,
        "sleep_velocity_threshold",
        settings.sleep_velocity_threshold,
    );
    settings.sleep_angular_velocity_threshold = float(
        source,
        "sleep_angular_velocity_threshold",
        settings.sleep_angular_velocity_threshold,
    );
    settings.time_to_sleep = float(source, "time_to_sleep", settings.time_to_sleep);
    settings.continuous_enabled = source.bool_or("continuous_enabled", settings.continuous_enabled);
    Ok(settings)
}

/// Writes the settings object of a scene file.
pub(crate) fn write_scene_settings(settings: &SceneSettings) -> Value {
    let mut result = Value::object();
    result.set("environment", write_environment(&settings.environment));
    result.set("acoustics", write_acoustics(&settings.acoustics));
    result.set("physics", write_physics(&settings.physics));
    result.set("destruction", write_destruction(&settings.destruction));
    result.set("starting_camera", guid_text(settings.starting_camera));
    result
}

/// Reads the settings object of a scene file.
pub(crate) fn read_scene_settings(source: &Value) -> Result<SceneSettings, String> {
    Ok(SceneSettings {
        environment: read_environment(source.find("environment"))?,
        acoustics: read_acoustics(source.find("acoustics")),
        physics: read_physics(source.find("physics"))?,
        destruction: read_destruction(source.find("destruction")),
        starting_camera: read_guid(source, "starting_camera")?,
    })
}
