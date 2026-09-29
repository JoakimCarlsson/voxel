#include "precipitation.hlsli"

struct PixelIn {
    float4 frag_coord : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] nointerpolation float4 shade : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint shape : TEXCOORD2;
};

float shape_alpha(PixelIn input) {
    const float2 uv = input.uv;
    if (input.shape == shape_streak) {
        const float across = 1.0 - uv.x * uv.x;
        const float along = saturate((uv.y + 1.0) * 0.5);
        return across * along * along;
    }
    return smoothstep(1.0, 0.25, length(uv));
}

float4 main(PixelIn input) : SV_Target0 {
    const float alpha = saturate(input.shade.a * shape_alpha(input));
    return float4(input.shade.rgb * alpha, alpha);
}
