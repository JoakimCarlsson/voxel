#include "frame.hlsli"
#include "world_pass.hlsli"

[[vk::binding(10, 0)]] StructuredBuffer<uint> world_candidates;

uint grid_voxel(GridRecord rec, int3 voxel) {
    const uint index = uint(voxel.x) +
                       rec.dims.x * (uint(voxel.y) + rec.dims.y * uint(voxel.z));
    const uint word = voxels[rec.voxel_word_offset + (index >> 2)];
    return (word >> ((index & 3u) * 8u)) & 0xFFu;
}

[numthreads(4, 4, 4)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    if (any(thread_id >= pc.size)) {
        return;
    }
    const int3 cell = pc.min + int3(thread_id);
    const float3 centre =
        frame.world_origin + (float3(cell) + 0.5) * frame.voxel_size;
    uint owner = 0u;
    for (uint i = 0u; i < pc.count; ++i) {
        const uint g = world_candidates[pc.value + i];
        const GridRecord rec = grids[g];
        const int3 voxel = int3(
            floor(world_to_grid(rec, centre - rec.origin) / frame.voxel_size));
        if (any(voxel < 0) || any(voxel >= int3(rec.dims))) {
            continue;
        }
        if (grid_voxel(rec, voxel) != 0u) {
            owner = max(owner, g + 1u);
        }
    }
    world_ids[uint3(cell)] = owner;
}
