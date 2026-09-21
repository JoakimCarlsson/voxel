#ifndef VOXEL_SKY_HLSLI
#define VOXEL_SKY_HLSLI

#include "frame.hlsli"

float3 sky(float3 direction) {
    const float t = direction.y;
    float3 color;
    if (t >= 0.0) {
        color = lerp(frame.sky_horizon, frame.sky_top, pow(t, 0.35));
    } else {
        color = lerp(frame.sky_horizon, frame.sky_ground, pow(-t, 0.35));
    }
    color *= frame.sky_energy;
    for (uint i = 0u; i < frame.light_count; ++i) {
        const Light light = lights[i];
        if (light.kind != kind_directional ||
            (light.flags & flag_in_sky) == 0u) {
            continue;
        }
        const float radius = max(atan(light.source_radius), 0.002);
        const float cos_angle = dot(direction, -light.direction);
        color += light.radiance *
                 smoothstep(cos(radius * 1.5 + 0.002), cos(radius), cos_angle);
    }
    return color;
}

#endif
