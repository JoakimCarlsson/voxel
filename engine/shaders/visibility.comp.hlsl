#include "frame.hlsli"
#include "world_trace.hlsli"
#include "light_sample.hlsli"
#include "particle_volume.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("r32ui")]]
RWTexture2D<uint> gbuffer_surface;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rg8")]]
RWTexture2D<float4> gbuffer_material;
[[vk::binding(3, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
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
    const int2 vpx = int2(thread_id.xy);
    if (any(uint2(vpx) >= visibility_extent())) {
        return;
    }
    const int2 px = representative_pixel(vpx);
    const float4 position = gbuffer_position[px];
    if (position.w <= 0.0) {
        visibility_out[vpx] = float4(1.0, 1.0, 1.0, 0.0);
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
    const uint cluster_base = cluster_base_of(px);

    float4 weights = float4(0.0, 0.0, 0.0, 0.0);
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
            LightSample s;
            if (!sample_light(light, p,
                              disc_sample(rand2(uint2(vpx), i + 1u)) *
                                  frame.shadow_softness,
                              s)) {
                continue;
            }
            const float n_dot_l = dot(normal, s.sampled);
            if (n_dot_l <= 0.0) {
                continue;
            }
            float visible = 1.0;
            if ((light.flags & flag_shadow) != 0u) {
                const uint steps_before = trace_steps;
                if (world_trace_any(p, self_p, s.sampled, s.t_max, self_grid)) {
                    visible = 0.0;
                } else if (frame.volume_shadows != 0u) {
                    visible = particle_transmittance(p, s.sampled, s.t_max, 0.0);
                }
                ray_counts.x += 1u;
                ray_counts.y += trace_steps - steps_before;
            }
            const float diffuse_weight =
                luminance(light.radiance) * s.attenuation * n_dot_l;
            const float specular_weight =
                diffuse_weight *
                specular_lobe(normal, view, s.sampled, n_dot_v, n_dot_l,
                              roughness,
                              widened_roughness(roughness, s.angular_radius));
            weights += float4(diffuse_weight * visible, diffuse_weight,
                              specular_weight * visible, specular_weight);
        }
    }
    const float diffuse_visibility =
        weights.y > 0.0 ? weights.x / weights.y : 1.0;
    const float specular_visibility =
        weights.w > 0.0 ? weights.z / weights.w : diffuse_visibility;

    float ambient_occlusion = 1.0;
    if (frame.ao_rays > 0u) {
        float occluded = 0.0;
        for (uint r = 0u; r < frame.ao_rays; ++r) {
            const float3 direction =
                cosine_hemisphere(rand2(uint2(vpx), 101u + r * 7u), normal);
            const uint steps_before = trace_steps;
            if (world_trace_any(p, self_p, direction, frame.ao_distance,
                                self_grid)) {
                occluded += 1.0;
            } else if (frame.volume_shadows != 0u) {
                occluded += 1.0 - particle_transmittance(p, direction,
                                                         frame.ao_distance, 0.0);
            }
            ray_counts.z += 1u;
            ray_counts.w += trace_steps - steps_before;
        }
        ambient_occlusion =
            1.0 - frame.ao_intensity * occluded / float(frame.ao_rays);
    }
    visibility_out[vpx] =
        float4(diffuse_visibility, specular_visibility, ambient_occlusion, 0.0);
    if (frame.profile_rays != 0u) {
        record_ray_stats(ray_counts);
    }
}
