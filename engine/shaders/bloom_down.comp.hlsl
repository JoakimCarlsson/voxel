#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> source_color;
[[vk::binding(1, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> output_color;

struct BloomConstants {
    float threshold;
    uint extract_bright;
    uint2 padding;
};
[[vk::push_constant]] BloomConstants bloom;

float3 filtered_color(int2 pixel, int2 source_size) {
    const float3 color = max(source_color[clamp(pixel, int2(0, 0), source_size - 1)].rgb,
                             0.0);
    if (bloom.extract_bright == 0u) {
        return color;
    }
    const float luminance = dot(color, float3(0.2126, 0.7152, 0.0722));
    const float knee = max(bloom.threshold * 0.5, 0.01);
    const float soft = clamp(luminance - bloom.threshold + knee, 0.0, 2.0 * knee);
    const float contribution = max(luminance - bloom.threshold, soft * soft / (4.0 * knee));
    return color * (contribution / max(luminance, 1e-4));
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    uint2 source_size;
    uint2 output_size;
    source_color.GetDimensions(source_size.x, source_size.y);
    output_color.GetDimensions(output_size.x, output_size.y);
    if (any(thread_id.xy >= output_size)) {
        return;
    }
    const int2 origin = int2(thread_id.xy) * 2;
    const int2 size = int2(source_size);
    const float3 color =
        (filtered_color(origin, size) +
         filtered_color(origin + int2(1, 0), size) +
         filtered_color(origin + int2(0, 1), size) +
         filtered_color(origin + int2(1, 1), size)) * 0.25;
    output_color[thread_id.xy] = float4(color, 1.0);
}
