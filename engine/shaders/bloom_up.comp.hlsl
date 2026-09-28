#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> low_color;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> high_color;
[[vk::binding(2, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> output_color;

float3 blurred_low(float2 coordinate, int2 size) {
    const int2 base = int2(floor(coordinate));
    const float2 fraction = coordinate - float2(base);
    float3 sum = 0.0;
    float weight_sum = 0.0;
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            const float weight = (1.0 - abs(float(x) - fraction.x) * 0.5) *
                                 (1.0 - abs(float(y) - fraction.y) * 0.5);
            sum += low_color[clamp(base + int2(x, y), int2(0, 0), size - 1)].rgb *
                   weight;
            weight_sum += weight;
        }
    }
    return sum / weight_sum;
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    uint2 low_size;
    uint2 output_size;
    low_color.GetDimensions(low_size.x, low_size.y);
    output_color.GetDimensions(output_size.x, output_size.y);
    if (any(thread_id.xy >= output_size)) {
        return;
    }
    const float2 coordinate = (float2(thread_id.xy) + 0.5) *
                              (float2(low_size) / float2(output_size)) - 0.5;
    const float3 color = lerp(high_color[thread_id.xy].rgb,
                              blurred_low(coordinate, int2(low_size)), 0.5);
    output_color[thread_id.xy] = float4(color, 1.0);
}
