struct PixelIn {
    float4 position : SV_Position;
    [[vk::location(0)]] float3 color : COLOR;
};

float4 main(PixelIn input) : SV_Target0 {
    return float4(input.color, 1.0);
}
