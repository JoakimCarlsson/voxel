#define VOXEL_COVER_WRITABLE
#include "world_trace.hlsli"

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const uint2 texel = thread_id.xy;
    if (any(texel >= uint2(weather_cover_size, weather_cover_size))) {
        return;
    }
    const float size = frame.shelter_extent / float(weather_cover_size);
    const float2 ground =
        frame.shelter_origin + (float2(texel) + 0.5) * size;
    const float top = frame.shelter_base + frame.shelter_range;
    float t_hit;
    if (world_trace_first(float3(ground.x, top, ground.y),
                          float3(0.0, -1.0, 0.0), frame.shelter_range, t_hit)) {
        weather_cover_map[texel] = top - t_hit;
    } else {
        weather_cover_map[texel] = no_cover_height;
    }
}
