struct VertexOut {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 clip_xy : TEXCOORD0;
};

VertexOut main(uint vertex_index : SV_VertexID) {
    const float2 corner =
        float2(float((vertex_index << 1u) & 2u), float(vertex_index & 2u));
    VertexOut output;
    output.clip_xy = corner * 2.0 - 1.0;
    output.position = float4(output.clip_xy, 0.0, 1.0);
    return output;
}
