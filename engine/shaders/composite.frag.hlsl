#include "frame.hlsli"
#include "tonemap.hlsli"
#include "weather.hlsli"

struct PixelIn {
    float4 frag_coord : SV_Position;
};

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> color_resolved;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> bloom_color;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> weather_layer;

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

struct PresentRect {
    float2 origin;
    float2 size;
};

[[vk::push_constant]] PresentRect present;

float3 shade(int2 px) {
    float3 color = color_resolved[px].rgb;
    if (frame.bloom_enabled != 0u && frame.bloom_intensity > 0.0) {
        color += sample_bloom(px) * frame.bloom_intensity;
    }
    if ((frame.weather_flags & weather_flag_sharp) != 0u) {
        const float4 layer = weather_layer[px];
        color = color * layer.a + layer.rgb;
    }
    color *= frame.exposure;
    if (frame.tonemapper == tonemapper_aces) {
        color = aces_preserving_hue(max(color, 0.0));
    }
    const float3 step_size = max(0.0089 * pow(max(color, 1e-4), 0.583), 0.0003);
    const float noise = weather_unit3(int3(px, int(frame.frame_index & 7u)), 7u) - 0.5;
    return max(color + step_size * noise, 0.0);
}

float4 main(PixelIn input) : SV_Target0 {
    const bool one_to_one = all(present.size == float2(frame.extent)) &&
                            all(present.origin == float2(0.0, 0.0));
    if (one_to_one) {
        return float4(shade(int2(input.frag_coord.xy)), 1.0);
    }
    const float2 unit = (input.frag_coord.xy - present.origin) / present.size;
    const float2 coordinate = unit * float2(frame.extent) - 0.5;
    const int2 base = int2(floor(coordinate));
    const float2 fraction = coordinate - float2(base);
    const int2 last = int2(frame.extent) - 1;
    const float3 a = shade(clamp(base, int2(0, 0), last));
    const float3 b = shade(clamp(base + int2(1, 0), int2(0, 0), last));
    const float3 c = shade(clamp(base + int2(0, 1), int2(0, 0), last));
    const float3 d = shade(clamp(base + int2(1, 1), int2(0, 0), last));
    return float4(lerp(lerp(a, b, fraction.x), lerp(c, d, fraction.x), fraction.y), 1.0);
}
