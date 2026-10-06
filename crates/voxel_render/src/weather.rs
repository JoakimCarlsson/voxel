//! The weather fields of the frame block: wind, surface weather, the cover map
//! that decides where precipitation stops, and lightning.

use voxel_math::{Vec3, select_clamp, select_max};

use crate::frame::{
    MAX_COVER_EXTENT, MIN_COVER_EXTENT, ParticleFieldCover, ParticleLayer, ParticleStyle,
    RenderFrame, VOXEL_SIZE_METERS, Vec2,
};
use crate::uniforms::FrameUniforms;

/// Side of the cover map in texels.
pub const COVER_MAP_SIZE: u32 = 256;

/// Snap of the cover map's base height in metres.
const COVER_MAP_SNAP: f32 = 16.0;

/// How far below the camera the cover map starts, in metres.
const COVER_MAP_BELOW: f32 = 96.0;

/// Height range the cover map covers, in metres.
const COVER_MAP_RANGE: f32 = 192.0;

/// The ceiling of a scene without geometry.
const COVER_MAP_FLOOR: f32 = -1.0e4;

/// Surface weather is shaded.
pub const FLAG_SURFACE: u32 = 1;

/// Particles of the sharp layer are drawn.
pub const FLAG_SHARP: u32 = 2;

/// The cover map is needed.
pub const FLAG_COVER: u32 = 4;

/// Whether any particle field stops at cover.
pub fn particles_use_cover(frame: &RenderFrame<'_>) -> bool {
    frame
        .particle_fields
        .iter()
        .any(|field| field.field.cover == ParticleFieldCover::Stop)
}

/// Whether any particle, field or impact is drawn in the sharp layer.
pub fn particles_are_sharp(frame: &RenderFrame<'_>) -> bool {
    let sharp = |style: &ParticleStyle| style.layer == ParticleLayer::Sharp;
    frame
        .particle_fields
        .iter()
        .any(|field| sharp(&field.style) || (field.impact.count > 0 && sharp(&field.impact.style)))
        || frame.particles.iter().any(|particle| {
            frame
                .particle_styles
                .get(particle.style as usize)
                .is_some_and(sharp)
        })
}

/// The weather pass flags of a frame.
pub fn weather_flags(frame: &RenderFrame<'_>) -> u32 {
    let surface = &frame.weather.surface;
    let mut flags = 0;
    if surface.wetness > 0.0 || surface.puddles > 0.0 || surface.snow > 0.0 {
        flags |= FLAG_SURFACE;
    }
    if particles_are_sharp(frame) {
        flags |= FLAG_SHARP;
    }
    if flags & FLAG_SURFACE != 0 || particles_use_cover(frame) {
        flags |= FLAG_COVER;
    }
    flags
}

/// The camera position, or the origin without a camera.
fn camera_position(frame: &RenderFrame<'_>) -> Vec3 {
    frame.camera.map_or(Vec3::ZERO, |camera| camera.position)
}

/// Side of the cover map in metres: large enough for the weather setting and
/// every field that stops at cover.
pub fn cover_map_extent(frame: &RenderFrame<'_>) -> f32 {
    let camera = camera_position(frame);
    let mut reach = 0.0_f32;
    for field in &frame.particle_fields {
        if field.field.cover != ParticleFieldCover::Stop {
            continue;
        }
        reach = select_max(
            select_max(
                reach,
                2.0 * ((field.center.x - camera.x).abs() + field.field.extents.x * 0.5),
            ),
            2.0 * ((field.center.z - camera.z).abs() + field.field.extents.z * 0.5),
        );
    }
    select_clamp(
        select_max(frame.weather.cover_extent, reach),
        MIN_COVER_EXTENT,
        MAX_COVER_EXTENT,
    )
}

/// The ground corner of the cover map, snapped to its texels around the camera.
pub fn cover_map_origin(frame: &RenderFrame<'_>) -> Vec2 {
    let centre = camera_position(frame);
    let extent = cover_map_extent(frame);
    let texel = extent / COVER_MAP_SIZE as f32;
    let half = extent * 0.5;
    Vec2::new(
        (centre.x / texel).floor() * texel - half,
        (centre.z / texel).floor() * texel - half,
    )
}

/// Lowest height of the cover map, snapped below the camera.
pub fn cover_map_base(frame: &RenderFrame<'_>) -> f32 {
    let height = frame.camera.map_or(0.0, |camera| camera.position.y);
    (height / COVER_MAP_SNAP).floor() * COVER_MAP_SNAP - COVER_MAP_BELOW
}

/// The highest point of the world volume or of any grid, or the floor value
/// without either.
pub fn cover_map_ceiling(frame: &RenderFrame<'_>) -> f32 {
    let volume = &frame.world_volume;
    let mut ceiling = COVER_MAP_FLOOR;
    if volume.enabled {
        ceiling = volume.origin.y + volume.dims.y as f32 * VOXEL_SIZE_METERS;
    }
    for grid in &frame.grids {
        let size = Vec3::new(
            grid.dims.x as f32 * VOXEL_SIZE_METERS,
            grid.dims.y as f32 * VOXEL_SIZE_METERS,
            grid.dims.z as f32 * VOXEL_SIZE_METERS,
        );
        for corner in 0..8u32 {
            let point = Vec3::new(
                if corner & 1 != 0 { size.x } else { 0.0 },
                if corner & 2 != 0 { size.y } else { 0.0 },
                if corner & 4 != 0 { size.z } else { 0.0 },
            );
            ceiling = select_max(ceiling, grid.transform.transform_point(point).y);
        }
    }
    ceiling
}

/// Writes the wind, surface weather, cover map and lightning fields.
pub fn write(uniforms: &mut FrameUniforms, frame: &RenderFrame<'_>) {
    let weather = &frame.weather;
    let surface = &weather.surface;
    uniforms.weather_wind = weather.wind.to_array();
    uniforms.snow_color = surface.snow_color.to_vec3().to_array();
    uniforms.wetness = surface.wetness;
    uniforms.puddles = surface.puddles;
    uniforms.snow_amount = surface.snow;
    uniforms.covered_wetness = surface.covered_wetness;
    uniforms.cover_extent = cover_map_extent(frame);
    uniforms.cover_origin = cover_map_origin(frame).to_array();
    uniforms.cover_base = cover_map_base(frame);
    uniforms.cover_range = COVER_MAP_RANGE;
    uniforms.cover_ceiling = cover_map_ceiling(frame);
    uniforms.lightning_radiance =
        (weather.lightning.color.to_vec3() * weather.lightning.flash).to_array();
    uniforms.weather_flags = weather_flags(frame);
}
