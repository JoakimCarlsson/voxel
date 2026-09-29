#ifndef VOXEL_FOG_SHADOW_HLSLI
#define VOXEL_FOG_SHADOW_HLSLI

#include "frame.hlsli"
#include "world_trace.hlsli"
#include "light_sample.hlsli"
#include "particle_volume.hlsli"

struct FogShadowVolume {
    float3 origin;
    float cell;
    uint3 dims;
    uint enabled;
    uint slice_begin;
};

[[vk::push_constant]] ConstantBuffer<FogShadowVolume> fog_shadow;

static const uint no_fog_sun = 0xFFFFFFFFu;

bool fog_lights_scene(Light light) {
    return (light.flags & flag_lights_scene) != 0u;
}

uint fog_sun_light() {
    if (fog_shadow.enabled == 0u) {
        return no_fog_sun;
    }
    for (uint l = 0u; l < frame.light_count; ++l) {
        const Light light = lights[l];
        if (light.kind == kind_directional && fog_lights_scene(light) &&
            (light.flags & flag_shadow) != 0u) {
            return l;
        }
    }
    return no_fog_sun;
}

float fog_light_visibility(Light light, float3 p, LightSample s) {
    if ((light.flags & flag_shadow) != 0u &&
        world_trace_any(p, p, s.sampled, s.t_max, no_grid)) {
        return 0.0;
    }
    if (frame.volume_shadows != 0u) {
        return particle_transmittance_coarse(p, s.sampled, s.t_max);
    }
    return 1.0;
}

#endif
