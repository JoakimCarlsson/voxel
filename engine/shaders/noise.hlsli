#ifndef VOXEL_NOISE_HLSLI
#define VOXEL_NOISE_HLSLI

#include "frame.hlsli"

static const float noise_pi = 3.14159265358979;
static const float2 r2_step = float2(0.7548776662, 0.5698402910);

float interleaved_gradient_noise(uint2 pixel) {
    const float2 p = float2(pixel);
    return frac(52.9829189 * frac(0.06711056 * p.x + 0.00583715 * p.y));
}

float2 rand2(uint2 pixel, uint salt) {
    const uint2 shift = uint2(salt * 17u + 3u, salt * 29u + 11u);
    const float2 base =
        float2(interleaved_gradient_noise(pixel + shift),
               interleaved_gradient_noise(pixel + shift.yx + uint2(7u, 5u)));
    return frac(base + float(frame.frame_index & 1023u) * r2_step);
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
