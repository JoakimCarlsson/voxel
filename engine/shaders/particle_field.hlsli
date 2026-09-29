#ifndef VOXEL_PARTICLE_FIELD_HLSLI
#define VOXEL_PARTICLE_FIELD_HLSLI

#include "cover.hlsli"
#include "fog.hlsli"
#include "particle.hlsli"
#include "particle_analytic.hlsli"

static const uint field_ramp_samples = 16u;
static const uint impact_samples = 8u;
static const float field_clock_wrap = 4096.0;
static const float field_speed_steps = 1024.0;
static const float field_two_pi = 6.28318530718;
static const float impact_duty = 0.25;
static const float impact_lift = 0.01;
static const float field_sway_ratio = 0.77;

static const uint field_flag_additive = 1u;
static const uint field_flag_cover_stop = 2u;
static const uint field_flag_analytic = 4u;

static const uint shape_soft = 0u;
static const uint shape_disc = 1u;
static const uint shape_streak = 2u;
static const uint shape_ring = 3u;
static const uint shape_additive_bit = 256u;

struct ParticleField {
    float3 center;
    uint seed;
    float3 extents;
    uint count;
    float3 velocity;
    float speed_random;
    float3 travel;
    float size_random;
    float3 drift;
    float size;
    float3 wind;
    float stretch;
    float3 sway;
    float alpha;
    float3 color;
    float energy;
    float3 phase;
    float twinkle;
    float edge_fade;
    float near_start;
    float near_end;
    float minimum_pixels;
    uint sprite;
    uint billboard;
    uint flags;
    float emission;
    float ambient_share;
    float anisotropy;
    float scatter_floor;
    float clock;
    uint impact_count;
    float impact_lifetime;
    float impact_size;
    float impact_scale_minimum;
    float impact_scale_maximum;
    uint impact_sprite;
    uint impact_billboard;
    uint impact_flags;
    float impact_energy;
    float impact_emission;
    float impact_ambient_share;
    float impact_anisotropy;
    float impact_scatter_floor;
    float4 palette[16];
    float4 impact_color[8];
    float4 impact_scale[2];
};

[[vk::binding(3, 1)]] StructuredBuffer<ParticleField> particle_fields;

static const float2 field_corners[4] = {float2(-1.0, -1.0), float2(1.0, -1.0),
                                        float2(1.0, 1.0), float2(-1.0, 1.0)};

struct FieldVertexOut {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] nointerpolation float4 shade : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint shape : TEXCOORD2;
};

FieldVertexOut field_culled() {
    FieldVertexOut output;
    output.position = float4(2.0, 2.0, 2.0, 1.0);
    output.uv = float2(0.0, 0.0);
    output.shade = float4(0.0, 0.0, 0.0, 0.0);
    output.shape = 0u;
    return output;
}

float field_unit(uint seed, uint index, uint salt) {
    const uint mixed = index * 0x9e3779b1u + salt * 0x85ebca6bu + seed * 0x27d4eb2fu;
    return float(particle_hash(mixed) >> 8u) / 16777216.0;
}

float3 field_unit3(uint seed, uint index, uint salt) {
    return float3(field_unit(seed, index, salt), field_unit(seed, index, salt + 1u),
                  field_unit(seed, index, salt + 2u));
}

float field_edge_fade(ParticleField field, float3 offset) {
    const float3 reach = abs(offset) / (field.extents * 0.5);
    return 1.0 - smoothstep(1.0 - field.edge_fade, 1.0, max(reach.x, max(reach.y, reach.z)));
}

float field_near_fade(ParticleField field, float distance) {
    return smoothstep(field.near_start, field.near_end, distance);
}

float3 field_wrap(float3 path, float3 center, float3 box) {
    return path + box * round((center - path) / box);
}

float field_pixels_per_world(float w) {
    return abs(frame.view_projection[1][1]) / w * float(frame.extent.y) * 0.5;
}

static const uint fog_samples = 4u;

float field_fog_transmittance(float3 world) {
    if (frame.fog_enabled == 0u || frame.fog_density <= 0.0) {
        return 1.0;
    }
    float optical_depth = 0.0;
    for (uint sample = 0u; sample < fog_samples; ++sample) {
        const float t = (float(sample) + 0.5) / float(fog_samples);
        optical_depth += fog_sigma(lerp(frame.camera_position, world, t));
    }
    return exp(-optical_depth * length(world - frame.camera_position) / float(fog_samples));
}

#endif
