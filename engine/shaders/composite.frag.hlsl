#include "frame.hlsli"
#include "tonemap.hlsli"

struct PixelIn {
    float4 frag_coord : SV_Position;
};

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> color_resolved;

float4 main(PixelIn input) : SV_Target0 {
    const int2 px = int2(input.frag_coord.xy);
    float3 color = color_resolved[px].rgb * frame.exposure;
    if (frame.tonemapper == tonemapper_aces) {
        color = aces(color);
    }
    return float4(color, 1.0);
}
