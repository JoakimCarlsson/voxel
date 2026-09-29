#ifndef VOXEL_PARTICLE_ANALYTIC_HLSLI
#define VOXEL_PARTICLE_ANALYTIC_HLSLI

#include "light_sample.hlsli"

static const float analytic_pi = 3.14159265;

float analytic_henyey_greenstein(float cos_theta, float g) {
    const float g2 = g * g;
    return (1.0 - g2) / (4.0 * analytic_pi * pow(1.0 + g2 - 2.0 * g * cos_theta, 1.5));
}

float3 particle_analytic_radiance(float3 position, float3 view_direction,
                                  float ambient_share, float anisotropy,
                                  float scatter_floor) {
    float3 radiance = frame.ambient * ambient_share;
    for (uint index = 0u; index < frame.light_count; ++index) {
        const Light light = lights[index];
        LightSample sample;
        if ((light.flags & flag_lights_scene) == 0u ||
            !sample_light(light, position, float2(0.0, 0.0), sample)) {
            continue;
        }
        const float phase = analytic_henyey_greenstein(dot(view_direction, sample.direction), anisotropy);
        radiance += light.radiance * (sample.attenuation * (phase + scatter_floor));
    }
    return radiance;
}

#endif
