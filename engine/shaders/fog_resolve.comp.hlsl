#include "frame.hlsli"
#include "fog.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> fog_noisy;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> fog_history_in;
[[vk::binding(3, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> fog_history_out;
[[vk::binding(4, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> fog_resolved;

static const float fog_blend = 0.12;

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 vpx = int2(thread_id.xy);
    const int2 extent = int2(visibility_extent());
    if (any(vpx >= extent)) {
        return;
    }
    if (frame.fog_enabled == 0u) {
        fog_history_out[vpx] = float4(0.0, 0.0, 0.0, 1.0);
        fog_resolved[vpx] = float4(0.0, 0.0, 0.0, 1.0);
        return;
    }
    float4 low = float4(1e9, 1e9, 1e9, 1e9);
    float4 high = float4(-1e9, -1e9, -1e9, -1e9);
    float4 mean = float4(0.0, 0.0, 0.0, 0.0);
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            const float4 tap = fog_noisy[clamp(vpx + int2(x, y), int2(0, 0), extent - 1)];
            low = min(low, tap);
            high = max(high, tap);
            mean += tap;
        }
    }
    mean /= 9.0;

    const int2 px = min(representative_pixel(vpx), int2(frame.extent) - 1);
    const float4 surface = gbuffer_position[px];
    float3 origin;
    float3 direction;
    fog_view_ray(px, origin, direction);
    const float depth = surface.w > 0.0 ? min(surface.w, frame.fog_distance)
                                        : frame.fog_distance;
    const float3 anchor = origin + direction * (depth * 0.5);
    const float4 clip = mul(frame.prev_view_projection, float4(anchor, 1.0));
    float4 result = mean;
    if (clip.w > 0.0 && frame.frame_index > 0u) {
        const float2 ndc = clip.xy / clip.w;
        const float2 uv = float2(ndc.x, ndc.y) * 0.5 + 0.5;
        const int2 previous = int2(uv * float2(extent));
        if (all(previous >= 0) && all(previous < extent)) {
            const float4 history = clamp(fog_history_in[previous], low, high);
            result = lerp(history, mean, fog_blend);
        }
    }
    fog_history_out[vpx] = result;
    fog_resolved[vpx] = result;
}
