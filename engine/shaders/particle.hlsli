#ifndef VOXEL_PARTICLE_HLSLI
#define VOXEL_PARTICLE_HLSLI

#include "frame.hlsli"

struct Particle {
    float3 position;
    float size;
    float3 velocity;
    float angle;
    float3 color;
    float alpha;
    uint style;
    uint seed;
    float age;
    uint pad;
};

struct ParticleStyle {
    uint sprite;
    uint billboard;
    uint shading;
    uint blend;
    float energy;
    float emission;
    float velocity_stretch;
    float soft_distance;
    float density;
    uint flags;
    float ambient_share;
    float anisotropy;
    float scatter_floor;
    float pad0;
    float pad1;
    float pad2;
};

struct ParticleLighting {
    float4 red;
    float4 green;
    float4 blue;
};

struct ParticlePush {
    uint count;
};

[[vk::push_constant]] ParticlePush particle_push;
[[vk::binding(0, 1)]] StructuredBuffer<Particle> particles;
[[vk::binding(1, 1)]] StructuredBuffer<ParticleStyle> particle_styles;

static const uint sprite_soft = 0u;
static const uint sprite_disc = 1u;
static const uint sprite_smoke = 2u;
static const uint sprite_cube = 3u;
static const uint sprite_streak = 4u;
static const uint sprite_ring = 5u;
static const uint billboard_camera = 0u;
static const uint billboard_velocity = 1u;
static const uint billboard_horizontal = 2u;
static const uint shading_unlit = 0u;
static const uint shading_lit = 1u;
static const uint shading_volumetric = 2u;
static const uint shading_analytic = 3u;
static const uint blend_additive = 1u;
static const uint style_self_shadow = 1u;
static const uint style_receive_shadows = 2u;

static const float sh_band0 = 0.282095;
static const float sh_band1 = 0.488603;
static const float sh_irradiance0 = 0.886227;
static const float sh_irradiance1 = 1.023328;
static const float cube_quad_scale = 0.9;

float3 particle_sh_irradiance(ParticleLighting lighting, float3 n) {
    const float4 basis = float4(sh_irradiance0, sh_irradiance1 * n.y,
                                sh_irradiance1 * n.z, sh_irradiance1 * n.x);
    return max(float3(dot(lighting.red, basis), dot(lighting.green, basis),
                      dot(lighting.blue, basis)),
               float3(0.0, 0.0, 0.0));
}

uint particle_hash(uint value) {
    value ^= value >> 16u;
    value *= 0x7FEB352Du;
    value ^= value >> 15u;
    value *= 0x846CA68Bu;
    value ^= value >> 16u;
    return value;
}

float particle_unit(uint seed, uint salt) {
    return float(particle_hash(seed ^ particle_hash(salt + 0x9E3779B9u)) >> 8u) /
           16777216.0;
}

float3 particle_view_direction(float3 world) {
    return frame.orthographic != 0u ? -frame.camera_forward
                                    : normalize(frame.camera_position - world);
}

float particle_view_distance(float3 world) {
    const float3 offset = world - frame.camera_position;
    return frame.orthographic != 0u ? dot(offset, frame.camera_forward)
                                    : length(offset);
}

float3x3 particle_rotation(uint seed, float angle) {
    const float z = particle_unit(seed, 101u) * 2.0 - 1.0;
    const float phi = particle_unit(seed, 102u) * 6.28318531;
    const float ring = sqrt(max(1.0 - z * z, 0.0));
    const float3 axis = float3(ring * cos(phi), ring * sin(phi), z);
    const float c = cos(angle);
    const float s = sin(angle);
    const float t = 1.0 - c;
    return float3x3(
        t * axis.x * axis.x + c, t * axis.x * axis.y - s * axis.z,
        t * axis.x * axis.z + s * axis.y, t * axis.x * axis.y + s * axis.z,
        t * axis.y * axis.y + c, t * axis.y * axis.z - s * axis.x,
        t * axis.x * axis.z - s * axis.y, t * axis.y * axis.z + s * axis.x,
        t * axis.z * axis.z + c);
}

#endif
