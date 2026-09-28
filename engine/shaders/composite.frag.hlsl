#include "frame.hlsli"
#include "tonemap.hlsli"

struct PixelIn {
    float4 frag_coord : SV_Position;
};

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> color_resolved;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> bloom_color;

float3 sample_bloom(int2 pixel) {
    uint2 size;
    bloom_color.GetDimensions(size.x, size.y);
    const float2 coordinate = (float2(pixel) + 0.5) *
                              (float2(size) / float2(frame.extent)) - 0.5;
    const int2 base = int2(floor(coordinate));
    const float2 fraction = coordinate - float2(base);
    const int2 last = int2(size) - 1;
    const float3 a = bloom_color[clamp(base, int2(0, 0), last)].rgb;
    const float3 b = bloom_color[clamp(base + int2(1, 0), int2(0, 0), last)].rgb;
    const float3 c = bloom_color[clamp(base + int2(0, 1), int2(0, 0), last)].rgb;
    const float3 d = bloom_color[clamp(base + int2(1, 1), int2(0, 0), last)].rgb;
    return lerp(lerp(a, b, fraction.x), lerp(c, d, fraction.x), fraction.y);
}

float4 main(PixelIn input) : SV_Target0 {
    const int2 px = int2(input.frag_coord.xy);
    float3 color = color_resolved[px].rgb;
    if (frame.bloom_enabled != 0u && frame.bloom_intensity > 0.0) {
        color += sample_bloom(px) * frame.bloom_intensity;
    }
    color *= frame.exposure;
    if (frame.tonemapper == tonemapper_aces) {
        color = aces_preserving_hue(max(color, 0.0));
    }
    return float4(color, 1.0);
}
