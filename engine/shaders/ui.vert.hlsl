struct VertexIn {
    [[vk::location(0)]] float2 position : POSITION;
    [[vk::location(1)]] float2 uv : TEXCOORD0;
    [[vk::location(2)]] float2 rect_center : TEXCOORD1;
    [[vk::location(3)]] float2 rect_half : TEXCOORD2;
    [[vk::location(4)]] float4 color : COLOR;
    [[vk::location(5)]] float2 shape : TEXCOORD3;
    [[vk::location(6)]] uint mode : TEXCOORD4;
};

struct VertexOut {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] float4 color : COLOR;
    [[vk::location(2)]] float2 local : TEXCOORD1;
    [[vk::location(3)]] float2 rect_half : TEXCOORD2;
    [[vk::location(4)]] float2 shape : TEXCOORD3;
    [[vk::location(5)]] nointerpolation uint mode : TEXCOORD4;
};

struct Screen {
    float2 scale;
    float2 translate;
};

[[vk::push_constant]] ConstantBuffer<Screen> screen;

VertexOut main(VertexIn input) {
    VertexOut output;
    const float2 clip = input.position * screen.scale + screen.translate;
    output.position = float4(clip, 0.0, 1.0);
    output.uv = input.uv;
    output.color = input.color;
    output.local = input.position - input.rect_center;
    output.rect_half = input.rect_half;
    output.shape = input.shape;
    output.mode = input.mode;
    return output;
}
