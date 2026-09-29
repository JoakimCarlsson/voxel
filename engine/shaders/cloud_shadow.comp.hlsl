#define VOXEL_CLOUD_SHADOW_WRITABLE
#include "clouds.hlsli"

static const uint cloud_shadow_steps = 24u;
static const float cloud_shadow_max_distance_m = 20000.0;

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const uint2 texel = thread_id.xy;
    if (any(texel >= uint2(cloud_shadow_size, cloud_shadow_size))) {
        return;
    }
    const float3 towards = frame.cloud_shadow_direction;
    if (frame.cloud_shadow_enabled == 0u || towards.y <= 0.0) {
        cloud_shadow_map[texel] = 1.0;
        return;
    }
    const float2 ground = frame.cloud_shadow_origin +
                          (float2(texel) + 0.5) / float(cloud_shadow_size) *
                              frame.cloud_shadow_extent;
    const float bottom_m = frame.cloud_bottom * 1000.0;
    const float top_m = bottom_m + frame.cloud_thickness * 1000.0;
    const float enter = bottom_m / towards.y;
    const float exit = min(top_m / towards.y, enter + cloud_shadow_max_distance_m);
    const float step = (exit - enter) / float(cloud_shadow_steps);
    float depth = 0.0;
    for (uint index = 0u; index < cloud_shadow_steps; ++index) {
        const float distance = enter + step * (float(index) + 0.5);
        const float3 position = float3(ground.x, 0.0, ground.y) + towards * distance;
        depth += cloud_extinction(cloud_density(
                     position, cloud_layer_height(position.y * 0.001), true)) *
                 step;
    }
    cloud_shadow_map[texel] = lerp(1.0, exp(-depth), frame.cloud_shadow_strength);
}
