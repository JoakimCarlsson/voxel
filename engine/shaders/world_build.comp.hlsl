#include "frame.hlsli"

static const uint build_group_size = 256u;

uint grid_material(GridRecord rec, uint index) {
    const uint word = voxels[rec.voxel_word_offset + (index >> 2)];
    return (word >> ((index & 3u) * 8u)) & 0xFFu;
}

[numthreads(256, 1, 1)]
void main(uint3 group_id : SV_GroupID, uint local : SV_GroupIndex) {
    const uint g = group_id.x;
    if (g >= frame.grid_count) {
        return;
    }
    const GridRecord rec = grids[g];
    const uint total = rec.dims.x * rec.dims.y * rec.dims.z;
    const int3 bounds = int3(frame.world_dims);
    const float half_voxel = 0.5 * frame.voxel_size;
    const float3 extent = half_voxel * (abs(rec.basis_x) + abs(rec.basis_y) +
                                        abs(rec.basis_z));

    for (uint index = local; index < total; index += build_group_size) {
        if (grid_material(rec, index) == 0u) {
            continue;
        }
        const uint x = index % rec.dims.x;
        const uint y = (index / rec.dims.x) % rec.dims.y;
        const uint z = index / (rec.dims.x * rec.dims.y);
        const float3 local_position =
            (float3(float(x), float(y), float(z)) + 0.5) * frame.voxel_size;
        const float3 world = rec.origin + grid_to_world(rec, local_position);
        const float3 base = (world - frame.world_origin) / frame.voxel_size;
        const float3 span = extent / frame.voxel_size;
        const int3 lo = max(int3(floor(base - span - 0.5)), int3(0, 0, 0));
        const int3 hi = min(int3(ceil(base + span - 0.5)), bounds - 1);

        for (int cz = lo.z; cz <= hi.z; ++cz) {
            for (int cy = lo.y; cy <= hi.y; ++cy) {
                for (int cx = lo.x; cx <= hi.x; ++cx) {
                    const int3 c = int3(cx, cy, cz);
                    const float3 centre =
                        frame.world_origin + (float3(c) + 0.5) * frame.voxel_size;
                    const float3 offset =
                        world_to_grid(rec, centre - rec.origin) - local_position;
                    if (all(abs(offset) <= half_voxel)) {
                        uint previous;
                        InterlockedMax(world_ids[uint3(c)], g + 1u, previous);
                    }
                }
            }
        }
    }
}
