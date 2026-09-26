#ifndef VOXEL_FOG_HLSLI
#define VOXEL_FOG_HLSLI

#include "frame.hlsli"

static const float fog_pi = 3.14159265;

float fog_sigma(float3 p) {
    return frame.fog_density * exp(-max(p.y - frame.fog_height, 0.0) * frame.fog_falloff);
}

float fog_phase(float cos_theta) {
    const float g = frame.fog_anisotropy;
    const float denominator = max(1.0 + g * g - 2.0 * g * cos_theta, 1e-4);
    return (1.0 - g * g) / (4.0 * fog_pi * denominator * sqrt(denominator));
}

void fog_view_ray(int2 px, out float3 origin, out float3 direction) {
    const float2 ndc = ((float2(px) + 0.5) / float2(frame.extent)) * 2.0 - 1.0;
    camera_ray(float2(ndc.x, -ndc.y), origin, direction);
}

#endif
