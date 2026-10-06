//! The cloud fields of the frame block.

use voxel_math::{Vec3, select_max};

use crate::frame::{RenderFrame, Vec2};
use crate::uniforms::{FrameHistory, FrameUniforms};

/// Side of the cloud shadow map in texels.
pub const CLOUD_SHADOW_SIZE: u32 = 256;

/// The cloud offset moved by the wind over the frame's time step; unchanged
/// when clouds are off.
pub fn advance_cloud_offset(offset: Vec3, frame: &RenderFrame<'_>) -> Vec3 {
    let clouds = &frame.environment.clouds;
    if !clouds.enabled {
        return offset;
    }
    offset + clouds.wind * select_max(frame.delta_seconds, 0.0)
}

/// The ground corner of the cloud shadow map, snapped to its texels around the
/// camera.
pub fn cloud_shadow_origin(frame: &RenderFrame<'_>) -> Vec2 {
    let centre = frame.camera.map_or(Vec3::ZERO, |camera| camera.position);
    let extent = frame.environment.clouds.shadow_extent;
    let texel = extent / CLOUD_SHADOW_SIZE as f32;
    let half = extent * 0.5;
    Vec2::new(
        (centre.x / texel).floor() * texel - half,
        (centre.z / texel).floor() * texel - half,
    )
}

/// Writes the cloud fields and the direction of the cloud shadow; they stay
/// zero when clouds are off.
pub fn write(uniforms: &mut FrameUniforms, frame: &RenderFrame<'_>, history: &FrameHistory) {
    let clouds = &frame.environment.clouds;
    if !clouds.enabled {
        return;
    }
    uniforms.clouds_enabled = 1;
    uniforms.cloud_coverage = clouds.coverage;
    uniforms.cloud_density = clouds.density;
    uniforms.cloud_type = clouds.cloud_type;
    uniforms.cloud_bottom = clouds.bottom * 0.001;
    uniforms.cloud_thickness = clouds.thickness * 0.001;
    uniforms.cloud_erosion = clouds.erosion;
    uniforms.cloud_shadow_strength = clouds.shadow;
    uniforms.cloud_offset = history.cloud_offset.to_array();
    uniforms.cloud_motion = history.cloud_motion.to_array();
    uniforms.cloud_shadow_extent = clouds.shadow_extent;
    uniforms.cloud_shape_scale = clouds.shape_scale;
    uniforms.cloud_detail_scale = clouds.detail_scale;
    uniforms.cloud_weather_scale = clouds.weather_scale;
    uniforms.cloud_extinction_scale = clouds.extinction;
    uniforms.cloud_forward_g = clouds.forward_scattering;
    uniforms.cloud_back_g = clouds.back_scattering;
    uniforms.cloud_back_weight = clouds.back_weight;
    uniforms.cloud_sun_scale = clouds.sun_scale;
    uniforms.cloud_ambient_scale = clouds.ambient_scale;
    uniforms.cloud_shadow_origin = cloud_shadow_origin(frame).to_array();
    uniforms.cloud_history_valid = u32::from(history.cloud_history_valid);
    for light in frame.lights.iter().filter(|light| light.cloud_shadow) {
        uniforms.cloud_shadow_enabled = 1;
        uniforms.cloud_shadow_direction = (-light.direction).to_array();
    }
}
