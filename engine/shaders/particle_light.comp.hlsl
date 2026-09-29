#include "frame.hlsli"
#include "world_trace.hlsli"
#include "light_sample.hlsli"
#include "particle.hlsli"
#include "particle_volume.hlsli"

[[vk::binding(2, 1)]] RWStructuredBuffer<ParticleLighting> particle_lighting;

static const float ambient_floor = 0.25;

void add_light(inout float4 red, inout float4 green, inout float4 blue,
               float3 radiance, float3 direction) {
    const float4 basis = float4(sh_band0, sh_band1 * direction.y,
                                sh_band1 * direction.z, sh_band1 * direction.x);
    red += radiance.r * basis;
    green += radiance.g * basis;
    blue += radiance.b * basis;
}

[numthreads(64, 1, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const uint index = thread_id.x;
    if (index >= particle_push.count) {
        return;
    }
    const Particle particle = particles[index];
    const ParticleStyle style = particle_styles[particle.style];
    ParticleLighting lighting;
    lighting.red = float4(0.0, 0.0, 0.0, 0.0);
    lighting.green = float4(0.0, 0.0, 0.0, 0.0);
    lighting.blue = float4(0.0, 0.0, 0.0, 0.0);
    if (style.shading == shading_unlit || style.shading == shading_analytic) {
        particle_lighting[index] = lighting;
        return;
    }
    const float3 p = particle.position;
    const bool self_shadow = style.shading == shading_volumetric &&
                             (style.flags & style_self_shadow) != 0u;
    const float start = particle.size * 0.25;

    float occlusion = 1.0;
    if (self_shadow) {
        occlusion = lerp(ambient_floor, 1.0,
                         particle_transmittance(p, float3(0.0, 1.0, 0.0), 1e4, start));
    }
    const float3 ambient = frame.ambient * (occlusion / (sh_irradiance0 * sh_band0));
    lighting.red.x += ambient.r * sh_band0;
    lighting.green.x += ambient.g * sh_band0;
    lighting.blue.x += ambient.b * sh_band0;

    for (uint l = 0u; l < frame.light_count; ++l) {
        const Light light = lights[l];
        if ((light.flags & flag_lights_scene) == 0u) {
            continue;
        }
        LightSample s;
        if (!sample_light(light, p, float2(0.0, 0.0), s)) {
            continue;
        }
        float visibility = 1.0;
        if ((style.flags & style_receive_shadows) != 0u &&
            (light.flags & flag_shadow) != 0u &&
            world_trace_any(p, p, s.sampled, s.t_max, no_grid)) {
            visibility = 0.0;
        }
        if (visibility > 0.0 && self_shadow) {
            visibility *= particle_transmittance(p, s.sampled, s.t_max, start);
        }
        if (visibility <= 0.0) {
            continue;
        }
        add_light(lighting.red, lighting.green, lighting.blue,
                  light.radiance * (s.attenuation * visibility), s.direction);
    }
    particle_lighting[index] = lighting;
}
