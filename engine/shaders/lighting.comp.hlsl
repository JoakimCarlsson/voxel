#include "frame.hlsli"
#include "light_sample.hlsli"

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
        return;
    }
    const float3 normal = surface_normal(gbuffer_surface[px]);
    const float3 p = position.xyz + normal * (1e-3 * frame.voxel_size);
    const float roughness = clamp(gbuffer_material[px].r, 0.02, 1.0);
    const float3 view = frame.orthographic != 0u
                            ? -frame.camera_forward
                            : normalize(frame.camera_position - position.xyz);
    const float n_dot_v = max(dot(normal, view), 1e-4);
    const uint cluster_base = cluster_base_of(px);

    float3 irradiance = float3(0.0, 0.0, 0.0);
    float3 specular = float3(0.0, 0.0, 0.0);
    for (uint word = 0u; word < frame.light_words; ++word) {
        uint bits = clusters[cluster_base + word];
        while (bits != 0u) {
            const uint bit = firstbitlow(bits);
            bits &= ~(1u << bit);
            const Light light = lights[word * 32u + bit];
            if ((light.flags & flag_lights_scene) == 0u) {
                continue;
            }
            LightSample s;
            if (!sample_light(light, p, float2(0.0, 0.0), s)) {
                continue;
            }
            const float n_dot_l = dot(normal, s.direction);
            if (n_dot_l <= 0.0) {
                continue;
            }
            const float energy = s.attenuation * n_dot_l;
            irradiance += light.radiance * energy;
            specular += light.radiance *
                        (energy * specular_lobe(normal, view, s.direction,
                                                n_dot_v, n_dot_l, roughness,
                                                widened_roughness(
                                                    roughness, s.angular_radius)));
        }
    }
    irradiance_out[px] = float4(irradiance, 0.0);
    specular_out[px] = float4(specular, 0.0);
}
