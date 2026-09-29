#define VOXEL_COVER_WRITABLE
#include "world_trace.hlsli"

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const uint2 texel = thread_id.xy;
    if (any(texel >= uint2(cover_map_size, cover_map_size))) {
        return;
    }
    const float size = frame.cover_extent / float(cover_map_size);
    const float2 ground =
        frame.cover_origin + (float2(texel) + 0.5) * size;
    const float top = frame.cover_base + frame.cover_range;
    float t_hit;
    if (world_trace_first(float3(ground.x, top, ground.y),
                          float3(0.0, -1.0, 0.0), frame.cover_range, t_hit)) {
        cover_map[texel] = top - t_hit;
    } else {
        cover_map[texel] = no_cover_height;
    }
}
