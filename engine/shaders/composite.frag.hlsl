#include "frame.hlsli"
#include "light_sample.hlsli"
#include "sky.hlsli"
#include "tonemap.hlsli"
#include "trace.hlsli"

struct PixelIn {
    float4 frag_coord : SV_Position;
    [[vk::location(0)]] float2 clip_xy : TEXCOORD0;
};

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

float4 upsampled_fog(int2 px) {
    const int2 last = int2(visibility_extent()) - 1;
    const float2 coord = (float2(px) + 0.5) * 0.5 - 0.5;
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
    bool found = false;
    for (uint grid = 0u; grid < frame.grid_count && grid < 64u; ++grid) {
        if ((frame.transmissive_grid_mask[grid >> 5u] &
             (1u << (grid & 31u))) == 0u) {
            continue;
        }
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
    const float3 tint = lerp(float3(1.0, 1.0, 1.0), base.rgb, 0.25);
    return background * tint * (transmission * (1.0 - fresnel)) +
           reflection * fresnel +
           base.rgb * frame.ambient *
               ((1.0 - transmission) * (1.0 - fresnel) / 3.14159265);
}

float4 main(PixelIn input) : SV_Target0 {
    const int2 px = int2(input.frag_coord.xy);
    const float4 position = gbuffer_position[px];
    float3 color;
    if (position.w <= 0.0) {
        float3 origin;
        float3 direction;
        camera_ray(float2(input.clip_xy.x, -input.clip_xy.y), origin, direction);
        color = frame.background_mode == background_sky
                    ? sky(direction)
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
    }
    if (any(frame.transmissive_grid_mask != uint2(0u, 0u))) {
        float3 origin;
        float3 direction;
        camera_ray(float2(input.clip_xy.x, -input.clip_xy.y), origin, direction);
        Hit glass;
        const float t_max = position.w > 0.0 ? position.w : 1e6;
        if (trace_front_glass(origin, direction, t_max, glass)) {
            color = shade_glass(glass, origin, direction, color);
        }
    }
    if (frame.fog_enabled != 0u) {
        const float4 fog = upsampled_fog(px);
        color = color * fog.a + fog.rgb;
    }
    const float4 particle = particle_light[px];
    color = color * particle.a + particle.rgb;
    color *= frame.exposure;
    if (frame.tonemapper == tonemapper_aces) {
        color = aces(color);
    }
    return float4(color, 1.0);
}
