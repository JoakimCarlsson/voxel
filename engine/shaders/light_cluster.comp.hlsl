#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;

static const uint tile_threads = 64u;

groupshared float3 tile_min[tile_threads];
groupshared float3 tile_max[tile_threads];
groupshared uint tile_any[tile_threads];

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID, uint3 group_id : SV_GroupID,
          uint local : SV_GroupIndex) {
    const int2 px = int2(thread_id.xy);

    float3 lo = float3(1e30, 1e30, 1e30);
    float3 hi = float3(-1e30, -1e30, -1e30);
    uint any_hit = 0u;
    if (all(uint2(px) < frame.extent)) {
        const float4 position = gbuffer_position[px];
        if (position.w > 0.0) {
            lo = position.xyz;
            hi = position.xyz;
            any_hit = 1u;
        }
    }
    tile_min[local] = lo;
    tile_max[local] = hi;
    tile_any[local] = any_hit;
    GroupMemoryBarrierWithGroupSync();

    for (uint stride = tile_threads / 2u; stride > 0u; stride >>= 1u) {
        if (local < stride) {
            tile_min[local] = min(tile_min[local], tile_min[local + stride]);
            tile_max[local] = max(tile_max[local], tile_max[local + stride]);
            tile_any[local] |= tile_any[local + stride];
        }
        GroupMemoryBarrierWithGroupSync();
    }

    const uint2 tile = group_id.xy;
    const uint tile_index = tile.y * frame.tile_count_x + tile.x;
    const uint base = tile_index * frame.light_words;

    for (uint word = local; word < frame.light_words; word += tile_threads) {
        clusters[base + word] = 0u;
    }
    GroupMemoryBarrierWithGroupSync();

    if (tile_any[0] == 0u) {
        return;
    }

    const float3 bounds_min = tile_min[0];
    const float3 bounds_max = tile_max[0];

    for (uint i = local; i < frame.light_count; i += tile_threads) {
        const Light light = lights[i];
        bool touches = true;
        if (light.kind != kind_directional) {
            const float3 closest = clamp(light.position, bounds_min, bounds_max);
            const float3 delta = light.position - closest;
            touches = dot(delta, delta) <= light.range * light.range;
        }
        if (!touches) {
            continue;
        }
        uint previous;
        InterlockedOr(clusters[base + (i >> 5u)], 1u << (i & 31u), previous);
    }
}
