#include "frame.hlsli"
#include "sky.hlsli"
#include "tonemap.hlsli"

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
        const float3 diffuse_color = albedo.rgb * (1.0 - metallic);
        const float3 specular_color = lerp(float3(0.04, 0.04, 0.04), albedo.rgb, metallic);
        const float3 ambient = frame.ambient * visibility.z;
        color = diffuse_color * (irradiance + ambient) +
                specular_color * (specular + ambient) + albedo.rgb * albedo.a;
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
