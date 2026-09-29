#include "frame.hlsli"

struct VertexOut {
    float4 position : SV_Position;
    [[vk::location(0)]] nointerpolation uint grid_index : TEXCOORD0;
};

struct BoxPush {
    uint first_grid;
};

[[vk::push_constant]] BoxPush pc;

static const uint box_indices[36] = {
    0u, 2u, 1u, 1u, 2u, 3u,
    4u, 5u, 6u, 5u, 7u, 6u,
    0u, 1u, 4u, 1u, 5u, 4u,
    2u, 6u, 3u, 3u, 6u, 7u,
    0u, 4u, 2u, 2u, 4u, 6u,
    1u, 3u, 5u, 3u, 7u, 5u};

VertexOut main(uint vertex_index : SV_VertexID, uint instance_index : SV_InstanceID) {
    VertexOut output;
    output.grid_index = visible_grids[pc.first_grid + instance_index];
    const GridRecord rec = grids[output.grid_index];
    const uint corner = box_indices[vertex_index];
    const float3 unit = float3(float(corner & 1u), float((corner >> 1u) & 1u),
                               float((corner >> 2u) & 1u));
    const float3 local = unit * float3(rec.dims) * frame.voxel_size;
    const float3 world = rec.origin + grid_to_world(rec, local);
    output.position = mul(frame.view_projection, float4(world, 1.0));
    return output;
}
