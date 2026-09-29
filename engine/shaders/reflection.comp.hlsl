#include "reflection.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("r32ui")]]
RWTexture2D<uint> gbuffer_surface;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rg8")]]
RWTexture2D<float4> gbuffer_material;
[[vk::binding(3, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> reflection_light;

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 vpx = int2(thread_id.xy);
    if (any(uint2(vpx) >= visibility_extent())) {
        return;
    }
    const int2 px = min(representative_pixel(vpx), int2(frame.extent) - 1);
    const float4 position = gbuffer_position[px];
    if (position.w <= 0.0 || gbuffer_material[px].r >= reflection_roughness) {
        reflection_light[vpx] = float4(0.0, 0.0, 0.0, 0.0);
        return;
    }
    const float3 normal = surface_normal(gbuffer_surface[px]);
    const float3 view = frame.orthographic != 0u
                            ? -frame.camera_forward
                            : normalize(frame.camera_position - position.xyz);
    const float3 mirror = reflect(-view, normal);
    reflection_light[vpx] =
        float4(reflected_radiance(position.xyz + normal * 0.03, mirror), 1.0);
}
