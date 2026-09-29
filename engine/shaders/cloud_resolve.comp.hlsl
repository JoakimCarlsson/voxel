#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> current_light;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> current_visibility;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_light_in;
[[vk::binding(3, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_visibility_in;
[[vk::binding(4, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_light_out;
[[vk::binding(5, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_visibility_out;
[[vk::binding(6, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> resolved_light;
[[vk::binding(7, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> resolved_visibility;

static const float cloud_blend = 0.1;

uint2 cloud_extent() {
    return (frame.extent + cloud_scale - 1u) / cloud_scale;
}

float3 cloud_view_direction(uint2 cell) {
    const float2 pixel = float2(cell * cloud_scale) + float(cloud_scale) * 0.5;
    const float2 ndc = pixel / float2(frame.extent) * 2.0 - 1.0;
    float3 origin;
    float3 direction;
    camera_ray(float2(ndc.x, -ndc.y), origin, direction);
    return direction;
}

bool previous_cell(float3 direction, out float2 cell) {
    cell = float2(0.0, 0.0);
    if (frame.orthographic != 0u) {
        return false;
    }
    const float4 clip = mul(frame.prev_view_projection, float4(direction, 0.0));
    if (clip.w <= 1e-6) {
        return false;
    }
    const float2 ndc = clip.xy / clip.w;
    if (any(abs(ndc) > 1.0)) {
        return false;
    }
    cell = (ndc * 0.5 + 0.5) * float2(frame.extent) / float(cloud_scale) - 0.5;
    return true;
}

void sample_history(float2 cell, out float4 light, out float4 visibility) {
    const int2 last = int2(cloud_extent()) - 1;
    const int2 base = int2(floor(cell));
    const float2 f = cell - float2(base);
    const int2 taps[4] = {base, base + int2(1, 0), base + int2(0, 1), base + int2(1, 1)};
    const float weights[4] = {(1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y),
                              (1.0 - f.x) * f.y, f.x * f.y};
    light = float4(0.0, 0.0, 0.0, 0.0);
    visibility = float4(0.0, 0.0, 0.0, 0.0);
    for (uint i = 0u; i < 4u; ++i) {
        const int2 tap = clamp(taps[i], int2(0, 0), last);
        light += history_light_in[tap] * weights[i];
        visibility += history_visibility_in[tap] * weights[i];
    }
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 cell = int2(thread_id.xy);
    const int2 last = int2(cloud_extent()) - 1;
    if (any(cell > last)) {
        return;
    }
    const float4 light = current_light[cell];
    const float4 visibility = current_visibility[cell];
    float4 light_min = light;
    float4 light_max = light;
    float4 visibility_min = visibility;
    float4 visibility_max = visibility;
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            const int2 tap = clamp(cell + int2(x, y), int2(0, 0), last);
            const float4 tap_light = current_light[tap];
            const float4 tap_visibility = current_visibility[tap];
            light_min = min(light_min, tap_light);
            light_max = max(light_max, tap_light);
            visibility_min = min(visibility_min, tap_visibility);
            visibility_max = max(visibility_max, tap_visibility);
        }
    }
    float4 out_light = light;
    float4 out_visibility = visibility;
    float2 previous;
    const float3 direction = cloud_view_direction(uint2(cell));
    const float cloud_km = visibility_max.a;
    const float3 moved = cloud_km > 0.0
                             ? direction * cloud_km - frame.cloud_motion * 0.001
                             : direction;
    if (frame.cloud_history_valid != 0u &&
        previous_cell(normalize(moved), previous)) {
        float4 history_light;
        float4 history_visibility;
        sample_history(previous, history_light, history_visibility);
        history_light = clamp(history_light, light_min, light_max);
        history_visibility = clamp(history_visibility, visibility_min, visibility_max);
        out_light = lerp(history_light, light, cloud_blend);
        out_visibility = lerp(history_visibility, visibility, cloud_blend);
    }
    history_light_out[cell] = out_light;
    history_visibility_out[cell] = out_visibility;
    resolved_light[cell] = out_light;
    resolved_visibility[cell] = out_visibility;
}
