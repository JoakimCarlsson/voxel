// Particle records and the helpers the particle shaders share. Needs frame.wgsl.

struct Particle {
    position: vec3<f32>,
    size: f32,
    velocity: vec3<f32>,
    angle: f32,
    color: vec3<f32>,
    alpha: f32,
    style: u32,
    seed: u32,
    age: f32,
    padding: u32,
}

struct ParticleStyle {
    sprite: u32,
    billboard: u32,
    shading: u32,
    blend: u32,
    energy: f32,
    emission: f32,
    velocity_stretch: f32,
    soft_distance: f32,
    density: f32,
    flags: u32,
    ambient_share: f32,
    anisotropy: f32,
    scatter_floor: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
}

struct ParticleLighting {
    red: vec4<f32>,
    green: vec4<f32>,
    blue: vec4<f32>,
}

const SPRITE_SOFT: u32 = 0u;
const SPRITE_DISC: u32 = 1u;
const SPRITE_SMOKE: u32 = 2u;
const SPRITE_CUBE: u32 = 3u;
const SPRITE_STREAK: u32 = 4u;
const SPRITE_RING: u32 = 5u;
const SPRITE_FLAME: u32 = 6u;
const BILLBOARD_CAMERA: u32 = 0u;
const BILLBOARD_VELOCITY: u32 = 1u;
const BILLBOARD_HORIZONTAL: u32 = 2u;
const SHADING_UNLIT: u32 = 0u;
const SHADING_LIT: u32 = 1u;
const SHADING_VOLUMETRIC: u32 = 2u;
const SHADING_ANALYTIC: u32 = 3u;
const BLEND_ADDITIVE: u32 = 1u;
const STYLE_SELF_SHADOW: u32 = 1u;
const STYLE_RECEIVE_SHADOWS: u32 = 2u;
const STYLE_CLIPPED: u32 = 4u;

const SH_BAND0: f32 = 0.282095;
const SH_BAND1: f32 = 0.488603;
const SH_IRRADIANCE0: f32 = 0.886227;
const SH_IRRADIANCE1: f32 = 1.023328;
const CUBE_QUAD_SCALE: f32 = 0.9;

const QUAD_CORNERS: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
);

fn particle_sh_irradiance(lighting: ParticleLighting, n: vec3<f32>) -> vec3<f32> {
    let basis = vec4<f32>(SH_IRRADIANCE0, SH_IRRADIANCE1 * n.y, SH_IRRADIANCE1 * n.z, SH_IRRADIANCE1 * n.x);
    return max(vec3<f32>(dot(lighting.red, basis), dot(lighting.green, basis), dot(lighting.blue, basis)), vec3<f32>(0.0));
}

fn particle_hash(input: u32) -> u32 {
    var value = input;
    value ^= value >> 16u;
    value *= 0x7FEB352Du;
    value ^= value >> 15u;
    value *= 0x846CA68Bu;
    value ^= value >> 16u;
    return value;
}

fn particle_unit(seed: u32, salt: u32) -> f32 {
    return f32(particle_hash(seed ^ particle_hash(salt + 0x9E3779B9u)) >> 8u) / 16777216.0;
}

fn particle_view_direction(world: vec3<f32>) -> vec3<f32> {
    if (frame.orthographic != 0u) {
        return -frame.camera_forward;
    }
    return normalize(frame.camera_position - world);
}

fn particle_view_distance(world: vec3<f32>) -> f32 {
    let offset = world - frame.camera_position;
    if (frame.orthographic != 0u) {
        return dot(offset, frame.camera_forward);
    }
    return length(offset);
}

fn particle_rotation(seed: u32, angle: f32) -> mat3x3<f32> {
    let z = particle_unit(seed, 101u) * 2.0 - 1.0;
    let phi = particle_unit(seed, 102u) * 6.28318531;
    let ring = sqrt(max(1.0 - z * z, 0.0));
    let axis = vec3<f32>(ring * cos(phi), ring * sin(phi), z);
    let c = cos(angle);
    let s = sin(angle);
    let t = 1.0 - c;
    let row0 = vec3<f32>(t * axis.x * axis.x + c, t * axis.x * axis.y - s * axis.z, t * axis.x * axis.z + s * axis.y);
    let row1 = vec3<f32>(t * axis.x * axis.y + s * axis.z, t * axis.y * axis.y + c, t * axis.y * axis.z - s * axis.x);
    let row2 = vec3<f32>(t * axis.x * axis.z - s * axis.y, t * axis.y * axis.z + s * axis.x, t * axis.z * axis.z + c);
    return transpose(mat3x3<f32>(row0, row1, row2));
}
