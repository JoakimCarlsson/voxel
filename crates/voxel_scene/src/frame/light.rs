//! The lights of a frame, the sky's attenuation of them and the choice of the
//! light that casts the cloud shadow.

use voxel_math::{Transform, Vec3, select_max};
use voxel_render::atmosphere::{AtmosphereParameters, SkyLight};
use voxel_render::frame::{Atmosphere, Color, Light, LightKind};
use voxel_slot::Handle;

/// Whether a directional light contributes light, a sky disc, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyMode {
    /// Both light and a sky disc.
    LightAndSky,
    /// Light only.
    LightOnly,
    /// A sky disc only.
    SkyOnly,
}

/// A light component as the scene holds it.
#[derive(Clone, Copy, Debug)]
pub struct LightSource {
    /// Which kind of light it is.
    pub kind: LightKind,
    /// The entity that owns the light.
    pub owner: Handle,
    /// Whether the light is enabled.
    pub enabled: bool,
    /// The light's global transform.
    pub transform: Transform,
    /// Colour.
    pub color: Color,
    /// Energy.
    pub energy: f32,
    /// Whether the light casts shadows.
    pub shadow: bool,
    /// Reach of a point or spot light.
    pub range: f32,
    /// Emitter radius of a point or spot light.
    pub size: f32,
    /// Cone angle of a spot light in degrees.
    pub spot_angle: f32,
    /// Softness of a spot light's cone edge.
    pub spot_blend: f32,
    /// Angular size of a directional light in degrees.
    pub angular_size: f32,
    /// How a directional light contributes.
    pub sky_mode: SkyMode,
    /// Whether a directional light may cast cloud shadows.
    pub cloud_shadow: bool,
}

/// The settings of the environment that the lights depend on.
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    /// Whether the sky model is the physical one.
    pub physical: bool,
    /// Haze of the sky.
    pub haze: f32,
    /// Colour of the ground the sky scatters off.
    pub ground: Color,
    /// The authored atmosphere.
    pub atmosphere: Atmosphere,
    /// Whether clouds are drawn.
    pub clouds_enabled: bool,
    /// Strength of the cloud shadow.
    pub cloud_shadow: f32,
}

/// Converts degrees to radians.
fn radians(degrees: f32) -> f32 {
    degrees * (std::f32::consts::PI / 180.0)
}

/// Fills the fields every light kind shares.
fn common(source: &LightSource) -> Light {
    Light {
        kind: source.kind,
        position: source.transform.origin,
        direction: -source.transform.basis.z,
        color: source.color,
        energy: source.energy,
        shadow: source.shadow,
        lights_scene: true,
        in_sky: false,
        ..Light::default()
    }
}

/// Converts a light component to its frame light.
pub fn convert(source: &LightSource) -> Light {
    let mut light = common(source);
    match source.kind {
        LightKind::Directional => {
            light.source_radius = (radians(source.angular_size) * 0.5).tan();
            light.lights_scene = source.sky_mode != SkyMode::SkyOnly;
            light.in_sky = source.sky_mode != SkyMode::LightOnly;
            light.casts_cloud_shadow = source.cloud_shadow;
        }
        LightKind::Point => {
            light.range = source.range;
            light.source_radius = source.size;
        }
        LightKind::Spot => {
            light.range = source.range;
            light.source_radius = source.size;
            light.spot_angle_degrees = source.spot_angle;
            light.spot_angle_blend = source.spot_blend;
        }
    }
    light
}

/// Attenuates the sky directional lights by the atmosphere's transmittance and
/// stops those it blocks completely from lighting the scene. Does nothing
/// unless the sky model is physical.
pub fn apply_atmosphere(lights: &mut [Light], sky: &Sky, camera_height: f32) {
    if !sky.physical {
        return;
    }
    let atmosphere =
        AtmosphereParameters::from_parts(camera_height, sky.haze, sky.ground, &sky.atmosphere);
    for light in lights {
        if light.kind != LightKind::Directional || !light.in_sky {
            continue;
        }
        let sky_light = SkyLight::from_parts(
            light.direction,
            light.color,
            light.energy,
            light.source_radius,
        );
        light.transmittance = atmosphere.sun_transmittance(&sky_light);
        let transmittance: Vec3 = light.transmittance;
        let strongest = select_max(
            select_max(transmittance.x, transmittance.y),
            transmittance.z,
        );
        if strongest <= 0.0 {
            light.lights_scene = false;
        }
    }
}

/// Marks the brightest sky directional light that casts cloud shadows as the
/// cloud shadow light. Does nothing when clouds or their shadows are disabled.
pub fn choose_cloud_shadow_light(lights: &mut [Light], sky: &Sky) {
    if !sky.clouds_enabled || sky.cloud_shadow <= 0.0 {
        return;
    }
    let mut brightest: Option<usize> = None;
    let mut brightest_luminance = 0.0_f32;
    for (index, light) in lights.iter().enumerate() {
        if light.kind != LightKind::Directional
            || !light.in_sky
            || !light.lights_scene
            || !light.casts_cloud_shadow
        {
            continue;
        }
        let luminance = light.energy
            * (light.color.r * light.transmittance.x
                + light.color.g * light.transmittance.y
                + light.color.b * light.transmittance.z);
        if luminance > brightest_luminance {
            brightest = Some(index);
            brightest_luminance = luminance;
        }
    }
    if let Some(index) = brightest {
        lights[index].cloud_shadow = true;
    }
}
