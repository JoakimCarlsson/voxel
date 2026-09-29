#ifndef VOXEL_COVER_HLSLI
#define VOXEL_COVER_HLSLI

#include "frame.hlsli"

static const float cover_tolerance = 0.06;
static const uint cover_path_steps = 96u;

float cover_height(float2 xz) {
    const float texel = frame.cover_extent / float(cover_map_size);
    const float2 coord = (xz - frame.cover_origin) / texel;
    if (any(coord < 0.0) || any(coord >= float(cover_map_size))) {
        return no_cover_height;
    }
    return cover_map[int2(coord)];
}

/**
 * Whether anything in the cover map lies on the path a falling particle took
 * to reach position, found by marching back up along its velocity one cover
 * texel at a time so a steep wind slant cannot step over a wall.
 */
bool cover_blocks_path(float3 position, float3 velocity) {
    const float speed = length(velocity);
    const float3 upwind = speed > 1e-4 ? -velocity / speed : float3(0.0, 1.0, 0.0);
    const float texel = frame.cover_extent / float(cover_map_size);
    for (uint step = 0u; step < cover_path_steps; ++step) {
        const float3 probe = position + upwind * (texel * float(step));
        if (probe.y > frame.cover_ceiling) {
            break;
        }
        if (probe.y < cover_height(probe.xz) - cover_tolerance) {
            return true;
        }
    }
    return false;
}

float cover_exposure(float3 position, float3 normal) {
    const float3 probe = position + normal * 0.12;
    return probe.y >= cover_height(probe.xz) - cover_tolerance ? 1.0 : 0.0;
}

#endif
