#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> color_resolved;
[[vk::binding(15, 0)]] RWStructuredBuffer<float> exposure_meter;

static const uint meter_side = 8u;
static const uint meter_threads = meter_side * meter_side;
static const uint meter_grid = 64u;
static const float meter_min_luminance = 1e-4;
static const float meter_max_luminance = 1e4;

groupshared float meter_sums[meter_threads];

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_GroupThreadID) {
    const uint lane = thread_id.y * meter_side + thread_id.x;
    const float2 extent = float2(frame.extent);
    float sum = 0.0;
    for (uint row = 0u; row < meter_side; ++row) {
        for (uint column = 0u; column < meter_side; ++column) {
            const uint2 cell = uint2(thread_id.x + column * meter_side,
                                     thread_id.y + row * meter_side);
            const int2 pixel = int2((float2(cell) + 0.5) / float(meter_grid) * extent);
            const float3 color = max(color_resolved[pixel].rgb, 0.0);
            const float luminance = dot(color, float3(0.2126, 0.7152, 0.0722));
            sum += log(clamp(luminance, meter_min_luminance, meter_max_luminance));
        }
    }
    meter_sums[lane] = sum;
    GroupMemoryBarrierWithGroupSync();
    for (uint stride = meter_threads / 2u; stride > 0u; stride >>= 1u) {
        if (lane < stride) {
            meter_sums[lane] += meter_sums[lane + stride];
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (lane == 0u) {
        exposure_meter[0] = meter_sums[0] / float(meter_grid * meter_grid);
        exposure_meter[1] = 1.0;
    }
}
