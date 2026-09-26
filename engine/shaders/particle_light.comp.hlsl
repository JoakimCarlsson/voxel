#include "frame.hlsli"
#include "world_trace.hlsli"
#include "light_sample.hlsli"
#include "particle.hlsli"

[[vk::binding(2, 1)]] RWStructuredBuffer<ParticleLighting> particle_lighting;

static const uint volume_steps = 48u;
static const float ambient_floor = 0.25;

float density_cell(int3 cell) {
    if (any(cell < 0) || any(cell >= int3(particle_push.volume_dims))) {
        return 0.0;
    }
    const uint3 dims = particle_push.volume_dims;
    return particle_density[uint(cell.x) + dims.x * (uint(cell.y) + dims.y * uint(cell.z))];
}

float density_at(float3 p) {
    const float3 g = (p - particle_push.volume_origin) / particle_push.volume_cell;
    const int3 base = int3(floor(g));
    const float3 f = g - float3(base);
    float sum = 0.0;
    for (uint corner = 0u; corner < 8u; ++corner) {
        const int3 offset = int3(corner & 1u, (corner >> 1u) & 1u, (corner >> 2u) & 1u);
        const float3 w = lerp(1.0 - f, f, float3(offset));
        sum += density_cell(base + offset) * w.x * w.y * w.z;
    }
    return sum;
}

float volume_transmittance(float3 p, float3 direction, float t_max, float start) {
    if (particle_push.volume_dims.x == 0u) {
        return 1.0;
    }
    const float cell = particle_push.volume_cell;
    const float3 low = particle_push.volume_origin;
    const float3 high = low + float3(particle_push.volume_dims - 1u) * cell;
    const float3 dir = direction + float3(direction == 0.0) * 1e-6;
    const float3 inv = 1.0 / dir;
    const float3 t0 = (low - p) * inv;
    const float3 t1 = (high - p) * inv;
    const float3 near_t = min(t0, t1);
    const float3 far_t = max(t0, t1);
    const float t_enter = max(max(max(near_t.x, near_t.y), near_t.z), start);
    const float t_exit = min(min(min(far_t.x, far_t.y), far_t.z), t_max);
    if (t_enter >= t_exit) {
        return 1.0;
    }
    float optical = 0.0;
    float t = t_enter + cell * 0.5;
    for (uint i = 0u; i < volume_steps && t < t_exit; ++i) {
        optical += density_at(p + direction * t);
        t += cell;
    }
    return exp(-optical * cell);
}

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
    if (style.shading == shading_unlit) {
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
                         volume_transmittance(p, float3(0.0, 1.0, 0.0), 1e4, start));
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
            visibility *= volume_transmittance(p, s.sampled, s.t_max, start);
        }
        if (visibility <= 0.0) {
            continue;
        }
        add_light(lighting.red, lighting.green, lighting.blue,
                  light.radiance * (s.attenuation * visibility), s.direction);
    }
    particle_lighting[index] = lighting;
}
