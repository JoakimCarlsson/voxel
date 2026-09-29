#include "clouds.hlsli"
#include "noise.hlsli"

[[vk::binding(3, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> cloud_light;
[[vk::binding(4, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> cloud_sky_visibility;

static const uint cloud_min_steps = 48u;
static const uint cloud_max_steps = 96u;
static const float cloud_stop_transmittance = 0.01;
static const uint cloud_haze_steps = 4u;

uint2 cloud_extent() {
    return (frame.extent + cloud_scale - 1u) / cloud_scale;
}

float3 cloud_view_direction(uint2 cell) {
    const float2 pixel = float2(cell * cloud_scale) + float(cloud_scale) * 0.5;
    const float2 ndc = pixel / float2(frame.extent) * 2.0 - 1.0;
    float3 origin;
    float3 direction;
    camera_ray(float2(ndc.x, -ndc.y), origin, direction);
    return direction;
}

float3 air_transmittance(float3 origin, float3 direction, float distance_km) {
    const float step = distance_km / float(cloud_haze_steps);
    float3 depth = float3(0.0, 0.0, 0.0);
    for (uint index = 0u; index < cloud_haze_steps; ++index) {
        const float3 p = origin + direction * (step * (float(index) + 0.5));
        depth += atmosphere_extinction(
                     atmosphere_density(length(p) - frame.atmosphere_ground)) *
                 step;
    }
    return exp(-depth);
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const uint2 cell = thread_id.xy;
    if (any(cell >= cloud_extent())) {
        return;
    }
    cloud_light[cell] = float4(0.0, 0.0, 0.0, 1.0);
    cloud_sky_visibility[cell] = float4(1.0, 1.0, 1.0, 0.0);
    const float3 direction = cloud_view_direction(cell);
    const float camera_altitude_km = frame.sky_altitude;
    const float3 origin = float3(0.0, frame.atmosphere_ground + camera_altitude_km, 0.0);
    const float radius = origin.y;
    const float mu = direction.y;
    const float bottom_radius = frame.atmosphere_ground + frame.cloud_bottom;
    const float top_radius = bottom_radius + frame.cloud_thickness;
    if (radius >= top_radius || atmosphere_ground_distance(radius, mu) >= 0.0) {
        return;
    }
    const float enter_km =
        radius < bottom_radius ? cloud_sphere_exit(radius, mu, bottom_radius) : 0.0;
    const float exit_km = cloud_sphere_exit(radius, mu, top_radius);
    const float max_km = cloud_max_distance_m * 0.001;
    if (enter_km >= max_km) {
        return;
    }
    const float end_km = min(exit_km, max_km);
    const uint steps = uint(lerp(float(cloud_max_steps), float(cloud_min_steps),
                                 saturate(mu * 2.0)));
    const float step_km = (end_km - enter_km) / float(steps);
    const float step_m = step_km * 1000.0;
    const float jitter = rand2(cell, 11u).x;

    const float3 entry = origin + direction * enter_km;
    float3 light_radiance[4];
    for (uint l = 0u; l < frame.sky_light_count; ++l) {
        light_radiance[l] =
            frame.sky_light_radiance[l].rgb *
            atmosphere_light_transmittance(entry, frame.sky_light_direction[l].xyz);
    }
    const float3 camera_ground = float3(frame.camera_position.x, 0.0,
                                        frame.camera_position.z);

    float3 radiance = float3(0.0, 0.0, 0.0);
    float transmittance = 1.0;
    float depth_sum = 0.0;
    float depth_weight = 0.0;
    for (uint index = 0u; index < steps; ++index) {
        const float t_km = enter_km + step_km * (float(index) + jitter);
        const float3 p = origin + direction * t_km;
        const float altitude_km = length(p) - frame.atmosphere_ground;
        const float height = cloud_layer_height(altitude_km);
        const float t_m = t_km * 1000.0;
        const float3 flat_position = camera_ground + direction * t_m;
        const float3 position =
            float3(flat_position.x, altitude_km * 1000.0, flat_position.z);
        const float fade = saturate(2.0 - 2.0 * t_m / cloud_max_distance_m);
        const float density = cloud_density(position, height, true) * fade;
        if (density <= 0.0) {
            continue;
        }
        const float extinction = cloud_extinction(density);
        float3 scattering =
            frame.ambient * (frame.cloud_ambient_scale * lerp(0.2, 1.0, height));
        for (uint l = 0u; l < frame.sky_light_count; ++l) {
            const float3 towards = frame.sky_light_direction[l].xyz;
            if (dot(light_radiance[l], light_radiance[l]) <= 0.0) {
                continue;
            }
            const float light_depth =
                cloud_light_depth(position, position.y, towards);
            const float cosine = dot(direction, towards);
            float scale = 1.0;
            for (uint octave = 0u; octave < cloud_octaves; ++octave) {
                scattering += light_radiance[l] * (frame.cloud_sun_scale * scale) *
                              exp(-light_depth * scale) *
                              cloud_phase(cosine, scale);
                scale *= 0.5;
            }
        }
        const float step_transmittance = exp(-extinction * step_m);
        radiance += transmittance * scattering * (1.0 - step_transmittance);
        depth_sum += transmittance * t_km;
        depth_weight += transmittance;
        transmittance *= step_transmittance;
        if (transmittance < cloud_stop_transmittance) {
            break;
        }
    }
    if (depth_weight <= 0.0) {
        return;
    }
    const float cloud_km = depth_sum / depth_weight;
    float3 air = float3(1.0, 1.0, 1.0);
    float3 haze = float3(0.0, 0.0, 0.0);
    if (frame.sky_model == sky_model_physical) {
        air = air_transmittance(origin, direction, cloud_km);
        const float3 full = atmosphere_light_transmittance(origin, direction);
        haze = saturate((1.0 - air) / max(1.0 - full, 1e-4));
    }
    cloud_light[cell] = float4(radiance * air, transmittance);
    cloud_sky_visibility[cell] =
        float4(transmittance + (1.0 - transmittance) * haze, cloud_km);
}
