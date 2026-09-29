#include "frame.hlsli"
#include "light_sample.hlsli"
#include "sky.hlsli"
#include "trace.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> gbuffer_albedo;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rg8")]]
RWTexture2D<float4> gbuffer_material;
[[vk::binding(3, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> irradiance_unshadowed;
[[vk::binding(4, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> specular_unshadowed;
[[vk::binding(5, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> visibility_filtered;
[[vk::binding(6, 1)]] VOXEL_READONLY [[vk::image_format("r32ui")]]
RWTexture2D<uint> gbuffer_surface;
[[vk::binding(7, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> particle_light;
[[vk::binding(8, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> fog_light;
[[vk::binding(10, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> cloud_light;
[[vk::binding(11, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> cloud_sky_visibility;


void upsampled_clouds(int2 px, out float4 light, out float3 visibility) {
    const int2 last = int2((frame.extent + cloud_scale - 1u) / cloud_scale) - 1;
    const float2 coord = (float2(px) + 0.5) / float(cloud_scale) - 0.5;
    const int2 base = int2(floor(coord));
    const float2 f = coord - float2(base);
    const int2 taps[4] = {base, base + int2(1, 0), base + int2(0, 1), base + int2(1, 1)};
    const float weights[4] = {(1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y),
                              (1.0 - f.x) * f.y, f.x * f.y};
    light = float4(0.0, 0.0, 0.0, 0.0);
    visibility = float3(0.0, 0.0, 0.0);
    for (uint i = 0u; i < 4u; ++i) {
        const int2 tap = clamp(taps[i], int2(0, 0), last);
        light += cloud_light[tap] * weights[i];
        visibility += cloud_sky_visibility[tap].rgb * weights[i];
    }
}

float3 clouded_sky(int2 px, float3 direction) {
    const SkyParts parts = sky_parts(direction);
    if (frame.clouds_enabled == 0u) {
        return parts.scattered + parts.space;
    }
    float4 light;
    float3 visibility;
    upsampled_clouds(px, light, visibility);
    return parts.scattered * visibility + light.rgb + parts.space * light.a;
}

float4 upsampled_fog(int2 px) {
    const int2 last = int2(fog_extent()) - 1;
    const float2 coord = (float2(px) + 0.5) / float(fog_scale) - 0.5;
    const int2 base = int2(floor(coord));
    const float2 f = coord - float2(base);
    const float4 a = fog_light[clamp(base, int2(0, 0), last)];
    const float4 b = fog_light[clamp(base + int2(1, 0), int2(0, 0), last)];
    const float4 c = fog_light[clamp(base + int2(0, 1), int2(0, 0), last)];
    const float4 d = fog_light[clamp(base + int2(1, 1), int2(0, 0), last)];
    return lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
}

static const float upsample_plane_tolerance = 0.25;

float3 upsampled_visibility(int2 px, float3 position, uint surface) {
    const float2 coord = float2(px) * 0.5;
    const int2 nearest = int2(round(coord));
    const int2 last = int2(visibility_extent()) - 1;
    const float3 normal = surface_normal(surface);
    const float inverse_tolerance =
        1.0 / (upsample_plane_tolerance * frame.voxel_size);
    float3 sum = float3(0.0, 0.0, 0.0);
    float weight_sum = 0.0;
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            const int2 tap = clamp(nearest + int2(x, y), int2(0, 0), last);
            const int2 tap_pixel = representative_pixel(tap);
            const float4 tap_position = gbuffer_position[tap_pixel];
            if (tap_position.w <= 0.0 || gbuffer_surface[tap_pixel] != surface) {
                continue;
            }
            const float2 offset = float2(tap) - coord;
            const float plane_distance =
                abs(dot(tap_position.xyz - position, normal));
            const float weight = exp(-2.0 * dot(offset, offset) -
                                     plane_distance * inverse_tolerance);
            sum += visibility_filtered[tap].xyz * weight;
            weight_sum += weight;
        }
    }
    if (weight_sum > 1e-6) {
        return sum / weight_sum;
    }
    return visibility_filtered[clamp(nearest, int2(0, 0), last)].xyz;
}

bool trace_front_glass(float3 origin, float3 direction, float t_max,
                       out Hit glass) {
    glass.t = t_max;
    glass.grid = 0u;
    glass.material = 0u;
    glass.face = 0u;
    const uint3 dims = uint3(transmissive_grids[0], transmissive_grids[1],
                             transmissive_grids[2]);
    const float cell = asfloat(transmissive_grids[3]);
    const float3 low = float3(asfloat(transmissive_grids[4]),
                              asfloat(transmissive_grids[5]),
                              asfloat(transmissive_grids[6]));
    const float3 dir = direction + float3(direction == 0.0) * 1e-6;
    const float3 inv = 1.0 / dir;
    const float3 o = (origin - low) / cell;
    const float3 bounds = float3(dims);
    const float3 t_lower = -o * inv;
    const float3 t_upper = (bounds - o) * inv;
    const float3 t_near = min(t_lower, t_upper);
    const float3 t_far = max(t_lower, t_upper);
    const float t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    const float t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_max / cell));
    if (t_entry >= t_exit) {
        return false;
    }
    const int3 step_dir = int3(sign(dir));
    const float3 t_delta = abs(inv);
    int3 c = clamp(int3(floor(o + dir * t_entry)), int3(0, 0, 0),
                   int3(dims) - 1);
    float3 t_next = (float3(c) + max(float3(step_dir), 0.0) - o) * inv;
    uint4 tested = uint4(no_grid, no_grid, no_grid, no_grid);
    bool found = false;
    const uint max_cells = dims.x + dims.y + dims.z + 3u;
    for (uint i = 0u; i < max_cells; ++i) {
        const uint entry =
            fallback_header_words +
            2u * ((uint(c.z) * dims.y + uint(c.y)) * dims.x + uint(c.x));
        const uint offset = transmissive_grids[entry];
        const uint count = transmissive_grids[entry + 1u];
        for (uint k = 0u; k < count; ++k) {
            const uint grid = transmissive_grids[offset + k];
            if (any(tested == grid)) {
                continue;
            }
            tested = uint4(grid, tested.xyz);
            Hit candidate;
            candidate.t = glass.t;
            candidate.grid = grid;
            candidate.material = 0u;
            candidate.face = 0u;
            if (!trace_grid(grid, origin, direction, glass.t, 1.0, candidate)) {
                continue;
            }
            const uint palette_offset = grids[grid].palette_offset;
            if (palette_surface(palette_offset, candidate.material).b > 0.0) {
                glass = candidate;
                found = true;
            }
        }
        int axis = 2;
        if (t_next.x < t_next.y && t_next.x < t_next.z) {
            axis = 0;
        } else if (t_next.y < t_next.z) {
            axis = 1;
        }
        if (found && glass.t <= t_next[axis] * cell) {
            break;
        }
        if (t_next[axis] >= t_exit) {
            break;
        }
        c[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        if (c[axis] < 0 || c[axis] >= int(dims[axis])) {
            break;
        }
    }
    return found;
}

float3 shade_glass(Hit glass, float3 origin, float3 direction,
                   float3 background) {
    const GridRecord grid = grids[glass.grid];
    const float4 base = palette_color(grid.palette_offset, glass.material);
    const float4 surface = palette_surface(grid.palette_offset, glass.material);
    const float3 position = origin + direction * glass.t;
    float3 normal = grid_to_world_normal(grid, face_normal(glass.face));
    if (dot(normal, direction) > 0.0) {
        normal = -normal;
    }
    const float3 view = -direction;
    const float n_dot_v = max(dot(normal, view), 1e-4);
    const float fresnel = 0.04 + 0.96 * pow(1.0 - n_dot_v, 5.0);
    const float roughness = clamp(surface.r, 0.02, 1.0);
    float3 reflection = frame.background_mode == background_sky
                            ? sky(reflect(direction, normal))
                            : frame.ambient;
    for (uint i = 0u; i < frame.light_count; ++i) {
        const Light light = lights[i];
        if ((light.flags & flag_lights_scene) == 0u) {
            continue;
        }
        LightSample sample;
        if (!sample_light(light, position, float2(0.0, 0.0), sample)) {
            continue;
        }
        const float n_dot_l = dot(normal, sample.direction);
        if (n_dot_l <= 0.0) {
            continue;
        }
        reflection += light.radiance *
                      (sample.attenuation * n_dot_l *
                       specular_lobe(normal, view, sample.direction, n_dot_v,
                                     n_dot_l, roughness, roughness));
    }
    const float transmission = saturate(surface.b);
    const float3 tint = lerp(float3(1.0, 1.0, 1.0), base.rgb, 0.5);
    return background * tint * (transmission * (1.0 - fresnel)) +
           reflection * fresnel +
           base.rgb * frame.ambient *
               ((1.0 - transmission) * (1.0 - fresnel) / 3.14159265);
}

[[vk::binding(12, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> reflection_light;

float3 upsampled_reflection(int2 px, float3 position, uint surface) {
    const float2 coord = float2(px) * 0.5;
    const int2 nearest = int2(round(coord));
    const int2 last = int2(visibility_extent()) - 1;
    const float3 normal = surface_normal(surface);
    const float inverse_tolerance =
        1.0 / (upsample_plane_tolerance * frame.voxel_size);
    float3 sum = float3(0.0, 0.0, 0.0);
    float weight_sum = 0.0;
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            const int2 tap = clamp(nearest + int2(x, y), int2(0, 0), last);
            const int2 tap_pixel = representative_pixel(tap);
            const float4 tap_position = gbuffer_position[tap_pixel];
            const float4 tap_light = reflection_light[tap];
            if (tap_position.w <= 0.0 || tap_light.a <= 0.0 ||
                gbuffer_surface[tap_pixel] != surface) {
                continue;
            }
            const float2 offset = float2(tap) - coord;
            const float plane_distance =
                abs(dot(tap_position.xyz - position, normal));
            const float weight = exp(-2.0 * dot(offset, offset) -
                                     plane_distance * inverse_tolerance);
            sum += tap_light.rgb * weight;
            weight_sum += weight;
        }
    }
    return weight_sum > 1e-6 ? sum / weight_sum : float3(-1.0, -1.0, -1.0);
}

float4 shade_pixel(int2 px) {
    const float4 position = gbuffer_position[px];
    float3 color;
    if (position.w <= 0.0) {
        float3 origin;
        float3 direction;
        const float2 ndc = (float2(px) + 0.5) / float2(frame.extent) * 2.0 - 1.0;
        camera_ray(float2(ndc.x, -ndc.y), origin, direction);
        color = frame.background_mode == background_sky
                    ? clouded_sky(px, direction)
                    : frame.background_color;
    } else {
        const float4 albedo = gbuffer_albedo[px];
        const float3 visibility =
            upsampled_visibility(px, position.xyz, gbuffer_surface[px]);
        const float3 irradiance = irradiance_unshadowed[px].rgb * visibility.x;
        const float3 specular = specular_unshadowed[px].rgb * visibility.y;
        const float metallic = gbuffer_material[px].g;
        const float roughness = gbuffer_material[px].r;
        const float3 normal = surface_normal(gbuffer_surface[px]);
        const float3 view = frame.orthographic != 0u
                                ? -frame.camera_forward
                                : normalize(frame.camera_position - position.xyz);
        const float n_dot_v = saturate(dot(normal, view));
        const float3 f0 = lerp(float3(0.04, 0.04, 0.04), albedo.rgb, metallic);
        const float3 grazing = max(float3(1.0 - roughness, 1.0 - roughness,
                                          1.0 - roughness), f0);
        const float3 fresnel = f0 + (grazing - f0) *
                                       pow(1.0 - n_dot_v, 5.0);
        const float3 diffuse_color = albedo.rgb * (1.0 - metallic) *
                                     (1.0 - fresnel);
        const float3 ambient = frame.ambient * visibility.z;
        color = diffuse_color * (irradiance * (1.0 / 3.14159265) + ambient) +
                fresnel * (specular + ambient) + albedo.rgb * albedo.a;
        if ((frame.weather_flags & weather_flag_surface) != 0u &&
            roughness < reflection_roughness) {
            const float3 reflection =
                upsampled_reflection(px, position.xyz, gbuffer_surface[px]);
            const float gloss = smoothstep(reflection_roughness, 0.05, roughness);
            const float3 reflectance =
                max(fresnel, float3(wet_reflectance, wet_reflectance, wet_reflectance) * gloss);
            if (reflection.x >= 0.0) {
                color += reflectance * (reflection - ambient) * gloss * reflection_strength;
            }
        }
    }
    float reactive = 0.0;
    if (frame.transmissive_grid_count > 0u) {
        float3 origin;
        float3 direction;
        const float2 ndc = (float2(px) + 0.5) / float2(frame.extent) * 2.0 - 1.0;
        camera_ray(float2(ndc.x, -ndc.y), origin, direction);
        Hit glass;
        const float t_max = position.w > 0.0 ? position.w : 1e6;
        if (trace_front_glass(origin, direction, t_max, glass)) {
            color = shade_glass(glass, origin, direction, color);
            reactive = 0.5;
        }
    }
    if (frame.fog_enabled != 0u) {
        const float4 fog = upsampled_fog(px);
        color = color * fog.a + fog.rgb;
    }
    const float4 particle = particle_light[px];
    color = color * particle.a + particle.rgb;
    return float4(color, reactive);
}
