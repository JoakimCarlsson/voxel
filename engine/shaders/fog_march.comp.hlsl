#include "fog_shadow.hlsli"
#include "fog.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> fog_noisy;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("r32f")]]
RWTexture3D<float> sun_visibility;

static const uint fog_steps = 6u;
static const uint fog_trace_period = 6u;
static const float fog_minimum_sigma = 1e-5;

float3 unshadowed(Light light, float3 p, float3 view_direction,
                  out LightSample s) {
    if ((light.flags & flag_lights_scene) == 0u ||
        !sample_light(light, p, float2(0.0, 0.0), s)) {
        return float3(0.0, 0.0, 0.0);
    }
    return light.radiance *
           (s.attenuation * fog_phase(dot(view_direction, s.direction)));
}

static const float fog_baked_tolerance = 0.1;

struct BakedVisibility {
    float value;
    bool agrees;
};

BakedVisibility baked_sun_visibility(float3 p) {
    const int3 last = int3(fog_shadow.dims) - 1;
    const float3 g = clamp((p - fog_shadow.origin) / fog_shadow.cell - 0.5,
                           float3(0.0, 0.0, 0.0), float3(last));
    const int3 base = min(int3(floor(g)), last);
    const int3 next = min(base + 1, last);
    const float3 f = g - float3(base);
    const float c000 = sun_visibility[int3(base.x, base.y, base.z)];
    const float c100 = sun_visibility[int3(next.x, base.y, base.z)];
    const float c010 = sun_visibility[int3(base.x, next.y, base.z)];
    const float c110 = sun_visibility[int3(next.x, next.y, base.z)];
    const float c001 = sun_visibility[int3(base.x, base.y, next.z)];
    const float c101 = sun_visibility[int3(next.x, base.y, next.z)];
    const float c011 = sun_visibility[int3(base.x, next.y, next.z)];
    const float c111 = sun_visibility[int3(next.x, next.y, next.z)];
    const float low = min(min(min(c000, c100), min(c010, c110)),
                          min(min(c001, c101), min(c011, c111)));
    const float high = max(max(max(c000, c100), max(c010, c110)),
                           max(max(c001, c101), max(c011, c111)));
    const float near_plane = lerp(lerp(c000, c100, f.x), lerp(c010, c110, f.x), f.y);
    const float far_plane = lerp(lerp(c001, c101, f.x), lerp(c011, c111, f.x), f.y);
    BakedVisibility baked;
    baked.value = lerp(near_plane, far_plane, f.z);
    baked.agrees = high - low < fog_baked_tolerance;
    return baked;
}

static const uint fog_light_slots = 8u;

struct FogLights {
    uint index[fog_light_slots];
    uint count;
};

FogLights ray_lights(float3 origin, float3 direction, float t_end) {
    FogLights found;
    found.count = 0u;
    for (uint l = 0u; l < frame.light_count && found.count < fog_light_slots; ++l) {
        const Light light = lights[l];
        if ((light.flags & flag_lights_scene) == 0u) {
            continue;
        }
        if (light.kind != kind_directional) {
            const float along = clamp(dot(light.position - origin, direction), 0.0, t_end);
            const float3 closest = origin + direction * along;
            const float3 offset = light.position - closest;
            if (dot(offset, offset) > light.range * light.range) {
                continue;
            }
        }
        found.index[found.count] = l;
        ++found.count;
    }
    return found;
}

struct FogShadow {
    uint sun;
    uint light;
    float visibility;
    bool trace;
};

float3 sampled_light(FogLights candidates, float3 p, float3 view_direction,
                     float choice, inout FogShadow shadow) {
    float total = 0.0;
    for (uint i = 0u; i < candidates.count; ++i) {
        LightSample s;
        total += luminance(
            unshadowed(lights[candidates.index[i]], p, view_direction, s));
    }
    if (total <= 0.0) {
        return float3(0.0, 0.0, 0.0);
    }
    float ticket = choice * total;
    for (uint i = 0u; i < candidates.count; ++i) {
        const uint index = candidates.index[i];
        const Light light = lights[index];
        LightSample s;
        const float3 radiance = unshadowed(light, p, view_direction, s);
        const float weight = luminance(radiance);
        if (weight <= 0.0) {
            continue;
        }
        ticket -= weight;
        if (ticket <= 0.0) {
            if (index == shadow.sun) {
                const BakedVisibility baked = baked_sun_visibility(p);
                if (baked.agrees) {
                    return radiance * (baked.value * total / weight);
                }
            }
            if (shadow.trace || shadow.light != index) {
                shadow.visibility = fog_light_visibility(light, p, s);
                shadow.light = index;
            }
            return radiance * (shadow.visibility * total / weight);
        }
    }
    return float3(0.0, 0.0, 0.0);
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 vpx = int2(thread_id.xy);
    if (any(uint2(vpx) >= fog_extent())) {
        return;
    }
    if (frame.fog_enabled == 0u) {
        fog_noisy[vpx] = float4(0.0, 0.0, 0.0, 1.0);
        return;
    }
    const int2 px = min(fog_representative_pixel(vpx), int2(frame.extent) - 1);
    const float4 surface = gbuffer_position[px];
    float3 origin;
    float3 direction;
    fog_view_ray(px, origin, direction);
    const float t_end = surface.w > 0.0 ? min(surface.w, frame.fog_distance)
                                        : frame.fog_distance;
    const float dt = t_end / float(fog_steps);
    const float jitter = rand2(uint2(vpx), 211u).x;
    const float3 ambient = frame.ambient * (frame.fog_ambient / fog_pi);
    const FogLights candidates = ray_lights(origin, direction, t_end);
    const uint phase_offset = (uint(vpx.x >> 3) + uint(vpx.y >> 3) * 2u + frame.frame_index) % fog_trace_period;
    const float choice = rand2(uint2(vpx), 300u).x;
    FogShadow shadow;
    shadow.sun = fog_sun_light();
    shadow.light = 0xFFFFFFFFu;
    shadow.visibility = 1.0;
    shadow.trace = true;
    float transmittance = 1.0;
    float3 scattered = float3(0.0, 0.0, 0.0);
    for (uint i = 0u; i < fog_steps; ++i) {
        const float3 p = origin + direction * ((float(i) + jitter) * dt);
        const float sigma = fog_sigma(p);
        if (sigma < fog_minimum_sigma) {
            continue;
        }
        shadow.trace = ((i + phase_offset) % fog_trace_period) == 0u;
        const float3 radiance =
            sampled_light(candidates, p, direction, choice, shadow) + ambient;
        const float absorbed = 1.0 - exp(-sigma * dt);
        scattered += transmittance * absorbed * radiance * frame.fog_color;
        transmittance *= 1.0 - absorbed;
    }
    fog_noisy[vpx] = float4(scattered, transmittance);
}
