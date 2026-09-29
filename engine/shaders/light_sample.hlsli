#ifndef VOXEL_LIGHT_SAMPLE_HLSLI
#define VOXEL_LIGHT_SAMPLE_HLSLI

#include "frame.hlsli"
#include "lighting.hlsli"
#include "noise.hlsli"

struct LightSample {
    float3 direction;
    float3 sampled;
    float attenuation;
    float angular_radius;
    float t_max;
};

uint cluster_base_of(int2 px) {
    const uint2 tile = uint2(px) / 8u;
    return (tile.y * frame.tile_count_x + tile.x) * frame.light_words;
}

bool sample_light(Light light, float3 p, float2 disc, out LightSample s) {
    s.attenuation = 1.0;
    s.angular_radius = light.source_radius;
    s.t_max = 1e6;
    float3 tangent;
    float3 bitangent;
    if (light.kind == kind_directional) {
        s.direction = -light.direction;
        if ((light.flags & flag_cloud_shadow) != 0u &&
            frame.cloud_shadow_enabled != 0u) {
            s.attenuation = cloud_shadow_at(p);
        }
        tangent_frame(s.direction, tangent, bitangent);
        s.sampled = normalize(s.direction + (tangent * disc.x + bitangent * disc.y) *
                                                light.source_radius);
        return true;
    }
    const float3 delta = light.position - p;
    const float d2 = dot(delta, delta);
    if (d2 > light.range * light.range) {
        s.direction = float3(0.0, 0.0, 0.0);
        s.sampled = float3(0.0, 0.0, 0.0);
        return false;
    }
    const float inverse_distance = rsqrt(max(d2, 1e-8));
    s.direction = delta * inverse_distance;
    s.angular_radius = light.source_radius * inverse_distance;
    s.attenuation = windowed_inverse_square(d2, light.inv_range_sq);
    if (light.kind == kind_spot) {
        s.attenuation *= spot_cone(dot(-s.direction, light.direction),
                                   light.spot_scale, light.spot_offset);
        if (s.attenuation <= 0.0) {
            s.sampled = s.direction;
            return false;
        }
    }
    tangent_frame(s.direction, tangent, bitangent);
    const float3 target =
        light.position + (tangent * disc.x + bitangent * disc.y) * light.source_radius;
    const float3 segment = target - p;
    const float segment_length = length(segment);
    s.sampled = segment / segment_length;
    s.t_max = segment_length - 1e-3;
    return true;
}

#endif
