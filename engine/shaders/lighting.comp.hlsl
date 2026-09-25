#include "frame.hlsli"
#include "world_trace.hlsli"
#include "noise.hlsli"
#include "lighting.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("r32ui")]]
RWTexture2D<uint> gbuffer_surface;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rg8")]]
RWTexture2D<float4> gbuffer_material;
[[vk::binding(3, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> irradiance_out;
[[vk::binding(4, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> specular_out;
[[vk::binding(5, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> visibility_out;
[[vk::binding(9, 0)]] RWStructuredBuffer<uint> ray_stats;

void add_wide(uint low, uint value) {
    uint previous;
    InterlockedAdd(ray_stats[low], value, previous);
    if (previous + value < previous) {
        InterlockedAdd(ray_stats[low + 1u], 1u);
    }
}

void record_ray_stats(uint4 counts) {
    const uint4 sums = WaveActiveSum(counts);
    if (WaveIsFirstLane()) {
        InterlockedAdd(ray_stats[0], sums.x);
        add_wide(1u, sums.y);
        InterlockedAdd(ray_stats[3], sums.z);
        add_wide(4u, sums.w);
    }
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 px = int2(thread_id.xy);
    if (any(uint2(px) >= frame.extent)) {
        return;
    }
    const float4 position = gbuffer_position[px];
    if (position.w <= 0.0) {
        irradiance_out[px] = float4(0.0, 0.0, 0.0, 0.0);
        specular_out[px] = float4(0.0, 0.0, 0.0, 0.0);
        visibility_out[px] = float4(1.0, 1.0, 1.0, 0.0);
        return;
    }
    const uint surface = gbuffer_surface[px];
    const uint self_grid = surface_grid(surface);
    const float3 normal = surface_normal(surface);
    const float3 p = position.xyz + normal * (1e-3 * frame.voxel_size);
    const float3 self_p = position.xyz + normal * (0.5 * frame.voxel_size);

    const float roughness = clamp(gbuffer_material[px].r, 0.02, 1.0);
    const float3 view = frame.orthographic != 0u
                            ? -frame.camera_forward
                            : normalize(frame.camera_position - position.xyz);
    const float n_dot_v = max(dot(normal, view), 1e-4);

    const uint2 tile = uint2(px) / 8u;
    const uint cluster_base =
        (tile.y * frame.tile_count_x + tile.x) * frame.light_words;

    float3 irradiance = float3(0.0, 0.0, 0.0);
    float3 specular = float3(0.0, 0.0, 0.0);
    float4 visibility_weights = float4(0.0, 0.0, 0.0, 0.0);
    uint4 ray_counts = uint4(0u, 0u, 0u, 0u);
    for (uint word = 0u; word < frame.light_words; ++word) {
        uint bits = clusters[cluster_base + word];
        while (bits != 0u) {
            const uint bit = firstbitlow(bits);
            bits &= ~(1u << bit);
            const uint i = word * 32u + bit;
            const Light light = lights[i];
            if ((light.flags & flag_lights_scene) == 0u) {
                continue;
            }
            const float2 d = disc_sample(rand2(uint2(px), i + 1u));
            float3 l;
            float3 to_light;
            float attenuation = 1.0;
            float angular_radius = light.source_radius;
            float t_max = 1e6;
            float3 tangent;
            float3 bitangent;
            if (light.kind == kind_directional) {
                l = -light.direction;
                tangent_frame(l, tangent, bitangent);
                to_light = normalize(
                    l + (tangent * d.x + bitangent * d.y) * light.source_radius);
            } else {
                const float3 delta = light.position - p;
                const float d2 = dot(delta, delta);
                if (d2 > light.range * light.range) {
                    continue;
                }
                const float inverse_distance = rsqrt(max(d2, 1e-8));
                l = delta * inverse_distance;
                angular_radius = light.source_radius * inverse_distance;
                attenuation = windowed_inverse_square(d2, light.inv_range_sq);
                if (light.kind == kind_spot) {
                    attenuation *= spot_cone(dot(-l, light.direction),
                                             light.spot_scale, light.spot_offset);
                    if (attenuation <= 0.0) {
                        continue;
                    }
                }
                tangent_frame(l, tangent, bitangent);
                const float3 target =
                    light.position +
                    (tangent * d.x + bitangent * d.y) * light.source_radius;
                const float3 segment = target - p;
                const float segment_length = length(segment);
                to_light = segment / segment_length;
                t_max = segment_length - 1e-3;
            }
            const float n_dot_l = dot(normal, l);
            const float sampled_n_dot_l = dot(normal, to_light);
            if (n_dot_l <= 0.0 && sampled_n_dot_l <= 0.0) {
                continue;
            }
            const float lobe_roughness =
                widened_roughness(roughness, angular_radius);
            if (n_dot_l > 0.0) {
                const float energy = attenuation * n_dot_l;
                irradiance += light.radiance * energy;
                specular += light.radiance *
                            (energy * specular_lobe(normal, view, l, n_dot_v,
                                                    n_dot_l, roughness,
                                                    lobe_roughness));
            }
            if (sampled_n_dot_l <= 0.0) {
                continue;
            }
            float visible = 1.0;
            if ((light.flags & flag_shadow) != 0u) {
                const uint steps_before = trace_steps;
                const bool blocked =
                    world_trace_any(p, self_p, to_light, t_max, self_grid);
                ray_counts.x += 1u;
                ray_counts.y += trace_steps - steps_before;
                if (blocked) {
                    visible = 0.0;
                }
            }
            const float diffuse_weight =
                luminance(light.radiance) * attenuation * sampled_n_dot_l;
            const float specular_weight =
                diffuse_weight * specular_lobe(normal, view, to_light, n_dot_v,
                                               sampled_n_dot_l, roughness,
                                               lobe_roughness);
            visibility_weights +=
                float4(diffuse_weight * visible, diffuse_weight,
                       specular_weight * visible, specular_weight);
        }
    }
    const float diffuse_visibility =
        visibility_weights.y > 0.0
            ? visibility_weights.x / visibility_weights.y
            : 1.0;
    const float specular_visibility =
        visibility_weights.w > 0.0
            ? visibility_weights.z / visibility_weights.w
            : diffuse_visibility;

    float ambient_occlusion = 1.0;
    if (frame.ao_rays > 0u) {
        uint occluded = 0u;
        for (uint r = 0u; r < frame.ao_rays; ++r) {
            const float3 direction =
                cosine_hemisphere(rand2(uint2(px), 101u + r * 7u), normal);
            const uint steps_before = trace_steps;
            const bool blocked = world_trace_any(p, self_p, direction,
                                                 frame.ao_distance, self_grid);
            ray_counts.z += 1u;
            ray_counts.w += trace_steps - steps_before;
            if (blocked) {
                ++occluded;
            }
        }
        ambient_occlusion =
            1.0 - frame.ao_intensity * float(occluded) / float(frame.ao_rays);
    }
    irradiance_out[px] = float4(irradiance, 0.0);
    specular_out[px] = float4(specular, 0.0);
    visibility_out[px] = float4(diffuse_visibility, specular_visibility,
                                ambient_occlusion, 0.0);
    if (frame.profile_rays != 0u) {
        record_ray_stats(ray_counts);
    }
}
