//! WGSL sources and the assembly of a shader from shared parts.

/// The frame block, grid records and camera helpers.
pub const FRAME: &str = include_str!("../shaders/frame.wgsl");

/// Builds the world volume.
pub const WORLD_VOLUME: &str = include_str!("../shaders/world_volume.wgsl");

/// Ray traversal of grids, the world volume and the cell index.
pub const TRACE: &str = include_str!("../shaders/trace.wgsl");

/// Lookups of the sky light volume.
pub const SKY_LIGHT: &str = include_str!("../shaders/sky_light.wgsl");

/// Per-pixel noise and sampling.
pub const NOISE: &str = include_str!("../shaders/noise.wgsl");

/// Light falloff and the specular lobe.
pub const LIGHTING: &str = include_str!("../shaders/lighting.wgsl");

/// Light sampling.
pub const LIGHT_SAMPLE: &str = include_str!("../shaders/light_sample.wgsl");

/// The atmosphere model.
pub const ATMOSPHERE: &str = include_str!("../shaders/atmosphere.wgsl");

/// The sky.
pub const SKY: &str = include_str!("../shaders/sky.wgsl");

/// Smoke transmittance.
pub const PARTICLE_VOLUME: &str = include_str!("../shaders/particle_volume.wgsl");

/// Fog density and phase.
pub const FOG: &str = include_str!("../shaders/fog.wgsl");

/// Procedural clouds.
pub const CLOUDS: &str = include_str!("../shaders/clouds.wgsl");

/// The cover map lookups.
pub const COVER: &str = include_str!("../shaders/cover.wgsl");

/// Surface weather.
pub const WEATHER: &str = include_str!("../shaders/weather.wgsl");

/// Particle records and helpers.
pub const PARTICLE: &str = include_str!("../shaders/particle.wgsl");

/// Ray-free particle lighting.
pub const PARTICLE_ANALYTIC: &str = include_str!("../shaders/particle_analytic.wgsl");

/// The block of the depth of field and motion blur passes.
pub const POST: &str = include_str!("../shaders/post.wgsl");

/// The previous pixel of a pixel's surface, shared by the disocclusion and temporal passes.
pub const REPROJECT: &str = include_str!("../shaders/reproject.wgsl");

/// The tone curve.
pub const TONEMAP_CURVE: &str = include_str!("../shaders/tonemap_curve.wgsl");

/// Creates a shader module from `parts` joined in order.
pub fn module(device: &wgpu::Device, label: &str, parts: &[&str]) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(parts.join("\n").into()),
    })
}
