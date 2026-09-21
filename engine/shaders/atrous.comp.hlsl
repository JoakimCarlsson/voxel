#include "frame.hlsli"
#include "lighting.hlsli"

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

static const float kernel[5] = {1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0,
                                1.0 / 16.0};

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 px = int2(thread_id.xy);
    if (any(uint2(px) >= frame.extent)) {
        return;
    }
    const float4 centre = filter_in[px];
    const float4 position = gbuffer_position[px];
    if (position.w <= 0.0) {
        filter_out[px] = centre;
        return;
    }
    const uint face = gbuffer_surface[px];
    const float centre_luminance = luminance(centre.rgb);
    const float position_scale = 1.0 / (2.0 * frame.voxel_size * float(pc.step));

    float4 sum = float4(0.0, 0.0, 0.0, 0.0);
    float weight_sum = 0.0;
    for (int axis = 0; axis < 2; ++axis) {
        for (int k = 0; k < 5; ++k) {
            if (axis == 1 && k == 2) {
                continue;
            }
            int2 offset = int2(0, 0);
            offset[axis] = (k - 2) * pc.step;
            const int2 tap = px + offset;
            if (any(tap < 0) || any(uint2(tap) >= frame.extent)) {
                continue;
            }
            const float4 tap_position = gbuffer_position[tap];
            if (tap_position.w <= 0.0) {
                continue;
            }
            if (gbuffer_surface[tap] != face) {
                continue;
            }
            const float4 value = filter_in[tap];
            const float plane_weight =
                exp(-length(tap_position.xyz - position.xyz) * position_scale);
            const float luminance_weight =
                exp(-abs(luminance(value.rgb) - centre_luminance) / 0.4);
            const float weight = kernel[k] * plane_weight * luminance_weight;
            sum += value * weight;
            weight_sum += weight;
        }
    }
    filter_out[px] = weight_sum > 0.0 ? sum / weight_sum : centre;
}
