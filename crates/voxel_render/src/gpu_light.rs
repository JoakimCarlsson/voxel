//! A light as the shaders read it.

use voxel_math::{Vec3, select_max};

use crate::frame::{Light, LightKind};

/// The light flag for casting shadows.
const FLAG_SHADOW: u32 = 1;

/// The light flag for lighting the scene.
const FLAG_LIGHTS_SCENE: u32 = 2;

/// The light flag for drawing a disc in the sky.
const FLAG_IN_SKY: u32 = 4;

/// The light flag for casting the cloud shadow.
const FLAG_CLOUD_SHADOW: u32 = 8;

/// Smallest difference of cone cosines the ramp is built from.
const MIN_CONE_RANGE: f32 = 1e-4;

/// One light with radiance, squared range reciprocal and spot cone folded in.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuLight {
    /// World position.
    pub position: [f32; 3],
    /// Kind: zero directional, one point, two spot.
    pub kind: u32,
    /// Direction the light faces.
    pub direction: [f32; 3],
    /// Reach in metres.
    pub range: f32,
    /// Colour times energy, tinted by the atmosphere.
    pub radiance: [f32; 3],
    /// One over the squared range.
    pub inv_range_sq: f32,
    /// Scale that maps a cosine onto the spot ramp.
    pub spot_scale: f32,
    /// Offset that maps a cosine onto the spot ramp.
    pub spot_offset: f32,
    /// Radius of the emitter.
    pub source_radius: f32,
    /// Shadow, scene, sky and cloud shadow flags.
    pub flags: u32,
}

impl From<&Light> for GpuLight {
    /// Converts a frame light, folding energy and transmittance into radiance.
    fn from(light: &Light) -> Self {
        let lit = light.color.to_vec3() * light.energy;
        let radiance = Vec3::new(
            lit.x * light.transmittance.x,
            lit.y * light.transmittance.y,
            lit.z * light.transmittance.z,
        );
        let (spot_scale, spot_offset) = if light.kind == LightKind::Spot {
            spot_cone(light.spot_angle_degrees, light.spot_angle_blend)
        } else {
            (0.0, 1.0)
        };
        let flag = |enabled: bool, bit: u32| if enabled { bit } else { 0 };
        Self {
            position: light.position.to_array(),
            kind: light.kind as u32,
            direction: light.direction.to_array(),
            range: light.range,
            radiance: radiance.to_array(),
            inv_range_sq: if light.range > 0.0 {
                1.0 / (light.range * light.range)
            } else {
                0.0
            },
            spot_scale,
            spot_offset,
            source_radius: light.source_radius,
            flags: flag(light.shadow, FLAG_SHADOW)
                | flag(light.lights_scene, FLAG_LIGHTS_SCENE)
                | flag(light.in_sky, FLAG_IN_SKY)
                | flag(light.cloud_shadow, FLAG_CLOUD_SHADOW),
        }
    }
}

/// The scale and offset that map a cosine onto the spot cone ramp, from the
/// outer angle in degrees and the share of it that blends to the inner edge.
fn spot_cone(angle_degrees: f32, blend: f32) -> (f32, f32) {
    let cos_outer = angle_degrees.to_radians().cos();
    let cos_inner = (angle_degrees * (1.0 - blend)).to_radians().cos();
    let scale = 1.0 / select_max(cos_inner - cos_outer, MIN_CONE_RANGE);
    (scale, -cos_outer * scale)
}
