struct PixelIn {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] float4 color : COLOR;
    [[vk::location(2)]] float2 local : TEXCOORD1;
    [[vk::location(3)]] float2 rect_half : TEXCOORD2;
    [[vk::location(4)]] float2 shape : TEXCOORD3;
    [[vk::location(5)]] nointerpolation uint mode : TEXCOORD4;
};

[[vk::binding(0, 0)]] Texture2D atlas : register(t0);
[[vk::binding(0, 0)]] SamplerState atlas_sampler : register(s0);

float rounded_box(float2 local, float2 half_extent, float radius) {
    const float2 inner = max(half_extent - radius, 0.0);
    const float2 outside = abs(local) - inner;
    return length(max(outside, 0.0)) + min(max(outside.x, outside.y), 0.0) -
           radius;
}

float4 main(PixelIn input) : SV_Target0 {
    float4 tint = input.color;

    if (input.mode == 1 || input.mode == 2) {
        const float radius = input.shape.x;
        const float distance =
            rounded_box(input.local, input.rect_half, radius);
        const float width = max(fwidth(distance), 0.0001);
        float coverage = saturate(0.5 - distance / width);
        if (input.mode == 2) {
            const float stroke = max(input.shape.y, 1.0);
            const float inner = distance + stroke;
            coverage -= saturate(0.5 - inner / width);
            coverage = saturate(coverage);
        }
        tint.a *= coverage;
    } else {
        const float4 texel = atlas.Sample(atlas_sampler, input.uv);
        if (input.mode == 3) {
            tint.a *= texel.a;
        } else {
            tint *= texel;
        }
    }

    if (tint.a <= 0.0) {
        discard;
    }
    return float4(tint.rgb * tint.a, tint.a);
}
