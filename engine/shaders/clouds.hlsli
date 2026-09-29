#ifndef VOXEL_CLOUDS_HLSLI
#define VOXEL_CLOUDS_HLSLI

#include "atmosphere.hlsli"
#include "frame.hlsli"

static const float cloud_shape_period_m = 6000.0;
static const float cloud_detail_period_m = 1500.0;
static const float cloud_weather_period_m = 40000.0;
static const float cloud_extinction_per_m = 0.06;
static const float cloud_max_distance_m = 60000.0;
static const float cloud_detail_wind = 1.6;
static const uint cloud_light_steps = 6u;
static const uint cloud_octaves = 3u;
static const float cloud_forward_g = 0.7;
static const float cloud_back_g = -0.25;
static const float cloud_back_weight = 0.3;
static const float cloud_sun_scale = 2.0;
static const float cloud_ambient_scale = 0.7;
static const float cloud_detail_erosion = 0.6;
static const float cloud_coverage_band = 0.7;
static const float cloud_coverage_curve = 0.65;
static const float cloud_edge_sharpness = 1.2;

[[vk::binding(0, 1)]] Texture3D<float4> cloud_shape_noise;
[[vk::binding(0, 1)]] SamplerState cloud_shape_sampler;
[[vk::binding(1, 1)]] Texture3D<float4> cloud_detail_noise;
[[vk::binding(1, 1)]] SamplerState cloud_detail_sampler;
[[vk::binding(2, 1)]] Texture2D<float4> cloud_weather_noise;
[[vk::binding(2, 1)]] SamplerState cloud_weather_sampler;

struct CloudWeather {
    float coverage;
    float type;
};

float cloud_remap(float value, float low, float high, float new_low, float new_high) {
    return new_low + (value - low) * (new_high - new_low) / (high - low);
}

float cloud_height_profile(float height, float type) {
    const float base = smoothstep(0.0, lerp(0.12, 0.06, type), height);
    const float top_start = lerp(0.08, 0.15, type);
    const float top_end = lerp(0.3, 1.0, type);
    const float top = saturate(cloud_remap(height, top_start, top_end, 1.0, 0.0));
    return base * sqrt(top);
}

CloudWeather cloud_weather(float2 position) {
    const float4 weather = cloud_weather_noise.SampleLevel(
        cloud_weather_sampler,
        (position - frame.cloud_offset.xz) / cloud_weather_period_m, 0.0);
    const float threshold = 1.0 - pow(frame.cloud_coverage, cloud_coverage_curve);
    CloudWeather result;
    result.coverage = saturate(
        cloud_remap(weather.r, threshold, threshold + cloud_coverage_band, 0.0, 1.0));
    result.type = saturate(frame.cloud_type + (weather.g - 0.5) * 0.5);
    return result;
}

float cloud_density(float3 position, float height, bool detailed) {
    if (height <= 0.0 || height >= 1.0) {
        return 0.0;
    }
    const CloudWeather weather = cloud_weather(position.xz);
    const float profile = cloud_height_profile(height, weather.type) * weather.coverage;
    if (profile <= 0.0) {
        return 0.0;
    }
    const float4 shape = cloud_shape_noise.SampleLevel(
        cloud_shape_sampler, (position - frame.cloud_offset) / cloud_shape_period_m,
        0.0);
    const float shape_fbm = shape.g * 0.625 + shape.b * 0.25 + shape.a * 0.125;
    float noise = saturate(cloud_remap(shape.r, shape_fbm - 1.0, 1.0, 0.0, 1.0));
    if (detailed) {
        const float3 detail_position =
            (position - frame.cloud_offset * cloud_detail_wind) / cloud_detail_period_m;
        const float3 detail =
            cloud_detail_noise.SampleLevel(cloud_detail_sampler, detail_position, 0.0)
                .rgb;
        const float detail_fbm = detail.r * 0.625 + detail.g * 0.25 + detail.b * 0.125;
        const float erosion =
            lerp(detail_fbm, 1.0 - detail_fbm, saturate(height * 3.0)) *
            cloud_detail_erosion * frame.cloud_erosion;
        noise = saturate(cloud_remap(noise, erosion, 1.0, 0.0, 1.0));
    }
    return saturate((noise - (1.0 - profile)) * cloud_edge_sharpness);
}

float cloud_extinction(float density) {
    return density * frame.cloud_density * cloud_extinction_per_m;
}

float cloud_layer_height(float altitude_km) {
    return (altitude_km - frame.cloud_bottom) / frame.cloud_thickness;
}

float cloud_sphere_exit(float radius, float mu, float sphere) {
    const float projected = radius * mu;
    const float discriminant =
        projected * projected + (sphere - radius) * (sphere + radius);
    return -projected + sqrt(max(discriminant, 0.0));
}

float cloud_hg(float cosine, float g) {
    const float g2 = g * g;
    const float denominator = 1.0 + g2 - 2.0 * g * cosine;
    return (1.0 - g2) / (4.0 * atmosphere_pi * denominator * sqrt(denominator));
}

float cloud_phase(float cosine, float eccentricity) {
    return lerp(cloud_hg(cosine, cloud_forward_g * eccentricity),
                cloud_hg(cosine, cloud_back_g * eccentricity), cloud_back_weight);
}

float cloud_light_depth(float3 position, float altitude_m, float3 towards) {
    const float thickness_m = frame.cloud_thickness * 1000.0;
    const float step = thickness_m / (float(cloud_light_steps) * max(towards.y, 0.25));
    float depth = 0.0;
    for (uint index = 0u; index < cloud_light_steps; ++index) {
        const float distance = step * (float(index) + 0.5);
        const float3 sample_position = position + towards * distance;
        const float sample_altitude = altitude_m + towards.y * distance;
        const float height = cloud_layer_height(sample_altitude * 0.001);
        depth += cloud_extinction(cloud_density(
                     float3(sample_position.x, sample_altitude, sample_position.z),
                     height, index < 2u)) *
                 step;
    }
    return depth;
}

#endif
