#include "particle_field.hlsli"

struct PixelIn {
    float4 frag_coord : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] nointerpolation float4 shade : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint shape : TEXCOORD2;
};

static const float ring_radius = 0.72;
static const float ring_width = 0.22;

float shape_alpha(float2 uv, uint shape) {
    const float r2 = dot(uv, uv);
    if (shape == shape_streak) {
        const float across = 1.0 - uv.x * uv.x;
        const float along = saturate((uv.y + 1.0) * 0.5);
        return across * along * along;
    }
    if (shape == shape_disc) {
        const float r = sqrt(r2);
        return saturate((1.0 - r) / max(fwidth(r) * 1.5, 1e-4));
    }
    if (shape == shape_ring) {
        const float r = sqrt(r2);
        const float band = saturate(1.0 - abs(r - ring_radius) / ring_width);
        return band * band * (3.0 - 2.0 * band) * saturate((1.0 - r) * 8.0);
    }
    const float falloff = saturate(1.0 - r2);
    return falloff * falloff;
}

float4 main(PixelIn input) : SV_Target0 {
    const bool additive = (input.shape & shape_additive_bit) != 0u;
    const float alpha = saturate(input.shade.a * shape_alpha(input.uv, input.shape & 255u));
    return float4(input.shade.rgb * alpha, additive ? 0.0 : alpha);
}
