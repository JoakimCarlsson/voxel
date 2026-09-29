#ifndef VOXEL_REFLECTION_HLSLI
#define VOXEL_REFLECTION_HLSLI

#include "light_sample.hlsli"
#include "sky.hlsli"
#include "world_trace.hlsli"

static const float reflection_distance = 60.0;
static const float overcast_sky_gain = 1.5;

float3 reflected_environment(float3 direction) {
    const float overcast = frame.clouds_enabled != 0u
                               ? saturate(frame.cloud_coverage * 1.15)
                               : 0.0;
    if (overcast >= 1.0) {
        return frame.ambient * overcast_sky_gain;
    }
    return lerp(sky(direction), frame.ambient * overcast_sky_gain, overcast);
}

float3 reflected_radiance(float3 origin, float3 direction) {
    Hit hit;
    if (!world_trace_closest(origin, direction, reflection_distance, hit)) {
        return reflected_environment(direction);
    }
    const GridRecord record = grids[hit.grid];
    const float4 color = palette_color(record.palette_offset, hit.material);
    const float3 normal = grid_to_world_normal(record, face_normal(hit.face));
    const float3 position = origin + direction * hit.t;
    float3 irradiance = float3(0.0, 0.0, 0.0);
    for (uint index = 0u; index < frame.light_count; ++index) {
        const Light light = lights[index];
        LightSample sample;
        if (light.kind != kind_directional ||
            (light.flags & flag_lights_scene) == 0u ||
            !sample_light(light, position, float2(0.0, 0.0), sample)) {
            continue;
        }
        const float lambert = saturate(dot(normal, sample.direction));
        if (lambert <= 0.0) {
            continue;
        }
        irradiance += light.radiance * (lambert * sample.attenuation);
    }
    const float3 lit = irradiance * (1.0 / 3.14159265) + frame.ambient;
    const float3 fogged = color.rgb * (lit + color.a);
    const float haze = exp(-hit.t * 0.004 * frame.fog_enabled);
    return lerp(reflected_environment(direction), fogged, haze);
}

#endif
