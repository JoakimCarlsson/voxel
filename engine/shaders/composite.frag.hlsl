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
        const float3 visibility = visibility_filtered[px].xyz;
        const float3 irradiance = irradiance_unshadowed[px].rgb * visibility.x;
        const float3 specular = specular_unshadowed[px].rgb * visibility.y;
        const float metallic = gbuffer_material[px].g;
        const float3 diffuse_color = albedo.rgb * (1.0 - metallic);
        const float3 specular_color = lerp(float3(0.04, 0.04, 0.04), albedo.rgb, metallic);
        const float3 ambient = frame.ambient * visibility.z;
        color = diffuse_color * (irradiance + ambient) +
                specular_color * (specular + ambient) + albedo.rgb * albedo.a;
    }
    color *= frame.exposure;
    if (frame.tonemapper == tonemapper_aces) {
        color = aces(color);
    }
    return float4(color, 1.0);
}
