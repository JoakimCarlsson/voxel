#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> filter_in;
[[vk::binding(1, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> filter_out;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(3, 1)]] VOXEL_READONLY [[vk::image_format("r32ui")]]
RWTexture2D<uint> gbuffer_surface;

struct Step {
    int step;
};

[[vk::push_constant]] Step pc;

static const float kernel[2] = {1.0 / 2.0, 1.0 / 4.0};
static const float converged_sigma = 0.15;
static const float fresh_sigma = 1.5;

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 px = int2(thread_id.xy);
    if (any(uint2(px) >= visibility_extent())) {
        return;
    }
    const float4 centre = filter_in[px];
    const float4 position = gbuffer_position[representative_pixel(px)];
    if (position.w <= 0.0) {
        filter_out[px] = centre;
        return;
    }
    const uint face = gbuffer_surface[representative_pixel(px)];
    const float position_scale = 1.0 / (4.0 * frame.voxel_size * float(pc.step));
    const float inverse_sigma =
        1.0 / lerp(converged_sigma, fresh_sigma, centre.w);

    float3 sum = float3(0.0, 0.0, 0.0);
    float3 weight_sum = float3(0.0, 0.0, 0.0);
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            const int2 tap = px + int2(x, y) * pc.step;
            if (any(tap < 0) || any(uint2(tap) >= visibility_extent())) {
                continue;
            }
            const int2 tap_pixel = representative_pixel(tap);
            const float4 tap_position = gbuffer_position[tap_pixel];
            if (tap_position.w <= 0.0 || gbuffer_surface[tap_pixel] != face) {
                continue;
            }
            const float3 value = filter_in[tap].xyz;
            const float plane_weight =
                exp(-length(tap_position.xyz - position.xyz) * position_scale);
            const float3 value_weight =
                exp(-abs(value - centre.xyz) * inverse_sigma);
            const float3 weight = kernel[abs(x)] * kernel[abs(y)] *
                                  plane_weight * value_weight;
            sum += value * weight;
            weight_sum += weight;
        }
    }
    filter_out[px] = float4(sum / max(weight_sum, 1e-6), centre.w);
}
