#ifndef VOXEL_NOISE_HLSLI
#define VOXEL_NOISE_HLSLI

#include "frame.hlsli"

static const float noise_pi = 3.14159265358979;
static const float2 r2_step = float2(0.7548776662, 0.5698402910);

static const uint roberts_a = 3518319155u;
static const uint roberts_b = 2882110345u;
static const uint roberts_c = 2360945575u;
static const uint2 salt_lattice_step = uint2(107u, 239u);
static const uint salt_frame_step = 1237u;
static const uint frame_period_mask = 4095u;

float2 r2_lattice(uint2 pixel) {
    const uint2 lattice =
        uint2(pixel.x * roberts_a + pixel.y * roberts_b,
              pixel.x * roberts_b + pixel.y * roberts_c);
    return float2(lattice >> 8u) / 16777216.0;
}

float2 rand2(uint2 pixel, uint salt) {
    const uint frame_step = (frame.frame_index + salt * salt_frame_step) &
                            frame_period_mask;
    return frac(r2_lattice(pixel + salt * salt_lattice_step) +
                float(frame_step) * r2_step);
}

float2 disc_sample(float2 u) {
    const float2 offset = 2.0 * u - 1.0;
    if (offset.x == 0.0 && offset.y == 0.0) {
        return float2(0.0, 0.0);
    }
    float radius;
    float phi;
    if (abs(offset.x) > abs(offset.y)) {
        radius = offset.x;
        phi = (noise_pi / 4.0) * (offset.y / offset.x);
    } else {
        radius = offset.y;
        phi = noise_pi / 2.0 - (noise_pi / 4.0) * (offset.x / offset.y);
    }
    return radius * float2(cos(phi), sin(phi));
}

void tangent_frame(float3 normal, out float3 tangent, out float3 bitangent) {
    const float3 helper =
        abs(normal.x) > 0.9 ? float3(0.0, 1.0, 0.0) : float3(1.0, 0.0, 0.0);
    tangent = normalize(cross(helper, normal));
    bitangent = cross(normal, tangent);
}

float3 cosine_hemisphere(float2 u, float3 normal) {
    const float2 d = disc_sample(u);
    const float z = sqrt(max(0.0, 1.0 - dot(d, d)));
    float3 tangent;
    float3 bitangent;
    tangent_frame(normal, tangent, bitangent);
    return normalize(tangent * d.x + bitangent * d.y + normal * z);
}

#endif
