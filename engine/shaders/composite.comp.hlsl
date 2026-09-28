#include "composite.hlsli"

[[vk::binding(9, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> color_current;

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 px = int2(thread_id.xy);
    if (any(uint2(px) >= frame.extent)) {
        return;
    }
    color_current[px] = shade_pixel(px);
}
