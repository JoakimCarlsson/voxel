//! The environment, weather and world volume of the stage, with the limits the
//! setters apply.

use voxel_document as doc;
use voxel_math::{Vec3, select_clamp, select_max};
use voxel_render::frame::{
    AmbientSource, Atmosphere, AutoExposure, BackgroundMode, Clouds, Color, DepthOfField,
    Environment, ExposureMode, Fog, MotionBlur, SkyModel, Tonemapper, WeatherMap, WorldVolume,
    WorldVolumeDims,
};
use voxel_scene::{volume_dims, volume_size};

/// The least exposure.
const MIN_EXPOSURE: f32 = 1e-4;

/// Converts an authored colour.
const fn color(value: doc::Color) -> Color {
    Color::new(value.r, value.g, value.b)
}

/// Converts a frame colour back to its authored form.
const fn authored_color(value: Color) -> doc::Color {
    doc::Color::new(value.r, value.g, value.b)
}

/// A pixel image the clouds read their weather from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeatherImage {
    /// Identifies the image so a renderer can tell when it changed.
    pub key: u64,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The pixels.
    pub pixels: Vec<u8>,
}

/// The sky, ambient light, post effects, fog, clouds and atmosphere of the
/// scene.
#[derive(Clone, Debug, Default)]
pub struct SceneEnvironment {
    /// The settings with their limits applied.
    values: Environment<'static>,
    /// The weather map of the clouds.
    weather_map: Option<WeatherImage>,
}

impl SceneEnvironment {
    /// The settings as the frame carries them.
    pub const fn values(&self) -> &Environment<'static> {
        &self.values
    }

    /// The settings with the weather map borrowed from the environment.
    pub fn frame(&self) -> Environment<'_> {
        let mut result: Environment<'_> = self.values;
        result.cloud_weather_map = self.weather_map.as_ref().map(|image| WeatherMap {
            key: image.key,
            width: image.width,
            height: image.height,
            pixels: &image.pixels,
        });
        result
    }

    /// Sets the cloud weather map.
    pub fn set_cloud_weather_map(&mut self, map: Option<WeatherImage>) {
        self.weather_map = map;
    }

    /// Sets the sky energy, never negative.
    pub fn set_sky_energy(&mut self, energy: f32) {
        self.values.sky_energy = select_max(energy, 0.0);
    }

    /// Sets the exposure, at least a small positive value.
    pub fn set_exposure(&mut self, exposure: f32) {
        self.values.exposure = select_max(exposure, MIN_EXPOSURE);
    }

    /// Sets the occlusion distance, clamped to 0.1 through 50.
    pub fn set_ambient_occlusion_distance(&mut self, meters: f32) {
        self.values.ao_distance = select_clamp(meters, 0.1, 50.0);
    }

    /// Sets the occlusion intensity, clamped to 0 through 1.
    pub fn set_ambient_occlusion_intensity(&mut self, intensity: f32) {
        self.values.ao_intensity = select_clamp(intensity, 0.0, 1.0);
    }

    /// Takes every setting of authored environment settings, applying the
    /// limit of each.
    pub fn apply_settings(&mut self, settings: &doc::EnvironmentSettings) {
        let values = &mut self.values;
        values.background_mode = match settings.background_mode {
            doc::BackgroundMode::Color => BackgroundMode::Color,
            doc::BackgroundMode::Sky => BackgroundMode::Sky,
        };
        values.background = color(settings.background);
        values.sky_model = match settings.sky_model {
            doc::SkyModel::Gradient => SkyModel::Gradient,
            doc::SkyModel::Physical => SkyModel::Physical,
        };
        values.sky_top = color(settings.sky_top);
        values.sky_horizon = color(settings.sky_horizon);
        values.sky_ground = color(settings.sky_ground);
        values.sky_energy = select_max(settings.sky_energy, 0.0);
        values.sky_haze = select_clamp(settings.sky_haze, 0.0, 10.0);
        values.star_energy = select_max(settings.star_energy, 0.0);
        let length = settings.star_axis.length();
        values.star_axis = if length > 1e-6 {
            settings.star_axis / length
        } else {
            Vec3::new(1.0, 0.0, 0.0)
        };
        values.star_rotation = settings.star_rotation;
        values.ambient_source = match settings.ambient_source {
            doc::AmbientSource::Color => AmbientSource::Color,
            doc::AmbientSource::Sky => AmbientSource::Sky,
        };
        values.ambient = color(settings.ambient);
        values.ambient_energy = select_max(settings.ambient_energy, 0.0);
        values.ao_enabled = settings.ambient_occlusion;
        values.ao_distance = select_clamp(settings.ambient_occlusion_distance, 0.1, 50.0);
        values.ao_intensity = select_clamp(settings.ambient_occlusion_intensity, 0.0, 1.0);
        values.soft_shadows_enabled = settings.soft_shadows_enabled;
        values.shadow_softness = select_clamp(settings.shadow_softness, 0.0, 4.0);
        values.taa_enabled = settings.taa_enabled;
        values.taa_history_weight = select_clamp(settings.taa_history_weight, 0.0, 0.95);
        values.bloom_enabled = settings.bloom_enabled;
        values.bloom_threshold = select_max(settings.bloom_threshold, 0.0);
        values.bloom_intensity = select_clamp(settings.bloom_intensity, 0.0, 1.0);
        values.exposure = select_max(settings.exposure, MIN_EXPOSURE);
        values.exposure_mode = match settings.exposure_mode {
            doc::ExposureMode::Manual => ExposureMode::Manual,
            doc::ExposureMode::Auto => ExposureMode::Auto,
        };
        values.auto_exposure = auto_exposure(&settings.auto_exposure);
        values.tonemapper = match settings.tonemapper {
            doc::Tonemapper::Linear => Tonemapper::Linear,
            doc::Tonemapper::Aces => Tonemapper::Aces,
            doc::Tonemapper::Exponential => Tonemapper::Exponential,
        };
        values.saturation = select_clamp(settings.saturation, 0.0, 4.0);
        values.color_balance = color(settings.color_balance);
        values.gamma = select_clamp(settings.gamma, 0.1, 4.0);
        values.depth_of_field = depth_of_field(&settings.depth_of_field);
        values.motion_blur = MotionBlur {
            enabled: settings.motion_blur.enabled,
            shutter: select_clamp(settings.motion_blur.shutter, 0.0, 1.0),
        };
        values.fog = fog(&settings.fog);
        values.clouds = clouds(&settings.clouds);
        values.atmosphere = atmosphere(&settings.atmosphere);
    }

    /// The settings in their authored form.
    pub fn settings(&self) -> doc::EnvironmentSettings {
        let values = &self.values;
        doc::EnvironmentSettings {
            background_mode: match values.background_mode {
                BackgroundMode::Color => doc::BackgroundMode::Color,
                BackgroundMode::Sky => doc::BackgroundMode::Sky,
            },
            background: authored_color(values.background),
            sky_model: match values.sky_model {
                SkyModel::Gradient => doc::SkyModel::Gradient,
                SkyModel::Physical => doc::SkyModel::Physical,
            },
            sky_top: authored_color(values.sky_top),
            sky_horizon: authored_color(values.sky_horizon),
            sky_ground: authored_color(values.sky_ground),
            sky_energy: values.sky_energy,
            sky_haze: values.sky_haze,
            star_energy: values.star_energy,
            star_axis: values.star_axis,
            star_rotation: values.star_rotation,
            ambient_source: match values.ambient_source {
                AmbientSource::Color => doc::AmbientSource::Color,
                AmbientSource::Sky => doc::AmbientSource::Sky,
            },
            ambient: authored_color(values.ambient),
            ambient_energy: values.ambient_energy,
            ambient_occlusion: values.ao_enabled,
            ambient_occlusion_distance: values.ao_distance,
            ambient_occlusion_intensity: values.ao_intensity,
            soft_shadows_enabled: values.soft_shadows_enabled,
            shadow_softness: values.shadow_softness,
            taa_enabled: values.taa_enabled,
            taa_history_weight: values.taa_history_weight,
            bloom_enabled: values.bloom_enabled,
            bloom_threshold: values.bloom_threshold,
            bloom_intensity: values.bloom_intensity,
            exposure: values.exposure,
            exposure_mode: match values.exposure_mode {
                ExposureMode::Manual => doc::ExposureMode::Manual,
                ExposureMode::Auto => doc::ExposureMode::Auto,
            },
            auto_exposure: doc::AutoExposure {
                minimum: values.auto_exposure.minimum,
                maximum: values.auto_exposure.maximum,
                speed: values.auto_exposure.speed,
                key: values.auto_exposure.key,
            },
            tonemapper: match values.tonemapper {
                Tonemapper::Linear => doc::Tonemapper::Linear,
                Tonemapper::Aces => doc::Tonemapper::Aces,
                Tonemapper::Exponential => doc::Tonemapper::Exponential,
            },
            saturation: values.saturation,
            color_balance: authored_color(values.color_balance),
            gamma: values.gamma,
            depth_of_field: doc::DepthOfField {
                enabled: values.depth_of_field.enabled,
                auto_focus: values.depth_of_field.auto_focus,
                focus_distance: values.depth_of_field.focus_distance,
                aperture: values.depth_of_field.aperture,
                max_radius: values.depth_of_field.max_radius,
            },
            motion_blur: doc::MotionBlur {
                enabled: values.motion_blur.enabled,
                shutter: values.motion_blur.shutter,
            },
            fog: doc::Fog {
                enabled: values.fog.enabled,
                color: authored_color(values.fog.color),
                density: values.fog.density,
                height: values.fog.height,
                falloff: values.fog.falloff,
                anisotropy: values.fog.anisotropy,
                distance: values.fog.distance,
                ambient: values.fog.ambient,
            },
            clouds: authored_clouds(&values.clouds),
            atmosphere: doc::Atmosphere {
                planet_radius: values.atmosphere.planet_radius,
                height: values.atmosphere.height,
                rayleigh: authored_color(values.atmosphere.rayleigh),
                rayleigh_height: values.atmosphere.rayleigh_height,
                mie_height: values.atmosphere.mie_height,
                mie_anisotropy: values.atmosphere.mie_anisotropy,
                ozone: values.atmosphere.ozone,
            },
        }
    }
}

/// Applies the limits of the auto exposure.
fn auto_exposure(settings: &doc::AutoExposure) -> AutoExposure {
    let minimum = select_max(settings.minimum, MIN_EXPOSURE);
    AutoExposure {
        minimum,
        maximum: select_max(settings.maximum, minimum),
        speed: select_max(settings.speed, 0.0),
        key: select_max(settings.key, MIN_EXPOSURE),
    }
}

/// Applies the limits of the depth of field.
fn depth_of_field(settings: &doc::DepthOfField) -> DepthOfField {
    DepthOfField {
        enabled: settings.enabled,
        auto_focus: settings.auto_focus,
        focus_distance: select_clamp(settings.focus_distance, 0.1, 10_000.0),
        aperture: select_clamp(settings.aperture, 0.0, 1.0),
        max_radius: select_clamp(settings.max_radius, 1.0, 32.0),
    }
}

/// Applies the limits of the fog.
fn fog(settings: &doc::Fog) -> Fog {
    Fog {
        enabled: settings.enabled,
        color: color(settings.color),
        density: select_max(settings.density, 0.0),
        height: settings.height,
        falloff: select_max(settings.falloff, 0.0),
        anisotropy: select_clamp(settings.anisotropy, -0.95, 0.95),
        distance: select_clamp(settings.distance, 1.0, 5000.0),
        ambient: select_max(settings.ambient, 0.0),
    }
}

/// Applies the limits of the clouds.
fn clouds(settings: &doc::Clouds) -> Clouds {
    Clouds {
        enabled: settings.enabled,
        coverage: select_clamp(settings.coverage, 0.0, 1.0),
        density: select_clamp(settings.density, 0.0, 10.0),
        cloud_type: select_clamp(settings.kind, 0.0, 1.0),
        bottom: select_clamp(settings.bottom, 0.0, 20000.0),
        thickness: select_clamp(settings.thickness, 100.0, 10000.0),
        erosion: select_clamp(settings.erosion, 0.0, 1.0),
        wind: settings.wind,
        shadow: select_clamp(settings.shadow, 0.0, 1.0),
        shape_scale: select_max(settings.shape_scale, 10.0),
        detail_scale: select_max(settings.detail_scale, 10.0),
        weather_scale: select_max(settings.weather_scale, 10.0),
        extinction: select_max(settings.extinction, 0.0),
        forward_scattering: select_clamp(settings.forward_scattering, -0.95, 0.95),
        back_scattering: select_clamp(settings.back_scattering, -0.95, 0.95),
        back_weight: select_clamp(settings.back_weight, 0.0, 1.0),
        sun_scale: select_max(settings.sun_scale, 0.0),
        ambient_scale: select_max(settings.ambient_scale, 0.0),
        ambient_dimming: select_clamp(settings.ambient_dimming, 0.0, 1.0),
        shadow_extent: select_clamp(settings.shadow_extent, 10.0, 100_000.0),
    }
}

/// Converts the clouds back to their authored form.
fn authored_clouds(clouds: &Clouds) -> doc::Clouds {
    doc::Clouds {
        enabled: clouds.enabled,
        coverage: clouds.coverage,
        density: clouds.density,
        kind: clouds.cloud_type,
        bottom: clouds.bottom,
        thickness: clouds.thickness,
        erosion: clouds.erosion,
        wind: clouds.wind,
        shadow: clouds.shadow,
        shape_scale: clouds.shape_scale,
        detail_scale: clouds.detail_scale,
        weather_scale: clouds.weather_scale,
        extinction: clouds.extinction,
        forward_scattering: clouds.forward_scattering,
        back_scattering: clouds.back_scattering,
        back_weight: clouds.back_weight,
        sun_scale: clouds.sun_scale,
        ambient_scale: clouds.ambient_scale,
        ambient_dimming: clouds.ambient_dimming,
        shadow_extent: clouds.shadow_extent,
    }
}

/// Applies the limits of the atmosphere.
fn atmosphere(settings: &doc::Atmosphere) -> Atmosphere {
    Atmosphere {
        planet_radius: select_clamp(settings.planet_radius, 1000.0, 1e8),
        height: select_clamp(settings.height, 100.0, 1e6),
        rayleigh: Color::new(
            select_max(settings.rayleigh.r, 0.0),
            select_max(settings.rayleigh.g, 0.0),
            select_max(settings.rayleigh.b, 0.0),
        ),
        rayleigh_height: select_max(settings.rayleigh_height, 1.0),
        mie_height: select_max(settings.mie_height, 1.0),
        mie_anisotropy: select_clamp(settings.mie_anisotropy, -0.95, 0.95),
        ozone: select_max(settings.ozone, 0.0),
    }
}

/// The environment the editor shows when a document has none of its own: a
/// dark flat background with a flat ambient light.
pub fn editor_environment() -> doc::EnvironmentSettings {
    doc::EnvironmentSettings {
        background_mode: doc::BackgroundMode::Color,
        background: doc::Color::new(0.078, 0.078, 0.086),
        ambient_source: doc::AmbientSource::Color,
        ambient: doc::Color::new(0.30, 0.31, 0.36),
        ambient_energy: 0.8,
        ..doc::EnvironmentSettings::default()
    }
}

/// Sets the size of a world volume in metres, rounded to its grid.
pub fn set_volume_size(volume: &mut WorldVolume, size: Vec3) {
    let dims = volume_dims(size);
    volume.dims = WorldVolumeDims {
        x: dims[0],
        y: dims[1],
        z: dims[2],
    };
}

/// The size of a world volume in metres.
pub fn volume_extent(volume: &WorldVolume) -> Vec3 {
    volume_size([volume.dims.x, volume.dims.y, volume.dims.z])
}
