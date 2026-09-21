#include "frame.hlsli"

struct VertexIn {
    [[vk::location(0)]] float3 position : POSITION;
    [[vk::location(1)]] float3 color : COLOR;
};

struct VertexOut {
    float4 position : SV_Position;
    [[vk::location(0)]] float3 color : COLOR;
};

VertexOut main(VertexIn input) {
    VertexOut output;
    output.position = mul(frame.view_projection, float4(input.position, 1.0));
    output.color = input.color;
    return output;
}
