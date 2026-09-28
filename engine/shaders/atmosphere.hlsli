#ifndef VOXEL_ATMOSPHERE_HLSLI
#define VOXEL_ATMOSPHERE_HLSLI

#include "frame.hlsli"

static const float atmosphere_pi = 3.14159265358979;
static const float atmosphere_ground_km = 6360.0;
static const float atmosphere_top_km = 6460.0;
static const float3 atmosphere_rayleigh_scattering =
    float3(5.802e-3, 13.558e-3, 33.1e-3);
static const float atmosphere_rayleigh_height_km = 8.0;
static const float atmosphere_mie_scattering = 3.996e-3;
static const float atmosphere_mie_extinction = 4.440e-3;
static const float atmosphere_mie_height_km = 1.2;
static const float atmosphere_mie_g = 0.8;
static const float3 atmosphere_ozone_absorption =
    float3(0.650e-3, 1.881e-3, 0.085e-3);
static const float atmosphere_ozone_centre_km = 25.0;
static const float atmosphere_ozone_half_width_km = 15.0;
static const float atmosphere_sky_gain = 6.0;
static const uint atmosphere_view_steps = 16u;
static const uint atmosphere_light_steps = 6u;

struct AtmosphereDensity {
    float rayleigh;
    float mie;
    float ozone;
};

struct AtmosphereView {
    float3 radiance;
    float3 transmittance;
};

AtmosphereDensity atmosphere_density(float altitude) {
    AtmosphereDensity density;
    density.rayleigh = exp(-altitude / atmosphere_rayleigh_height_km);
    density.mie = exp(-altitude / atmosphere_mie_height_km);
    density.ozone = max(0.0, 1.0 - abs(altitude - atmosphere_ozone_centre_km) /
                                       atmosphere_ozone_half_width_km);
    return density;
}

float3 atmosphere_extinction(AtmosphereDensity density) {
    return atmosphere_rayleigh_scattering * density.rayleigh +
           atmosphere_mie_extinction * frame.sky_haze * density.mie +
           atmosphere_ozone_absorption * density.ozone;
}

float atmosphere_ground_distance(float radius, float mu) {
    if (mu >= 0.0) {
        return -1.0;
    }
    const float height = radius - atmosphere_ground_km;
    const float projected = radius * mu;
    const float discriminant =
        projected * projected - height * (radius + atmosphere_ground_km);
    if (discriminant < 0.0) {
        return -1.0;
    }
    return -projected - sqrt(discriminant);
}

float atmosphere_top_distance(float radius, float mu) {
    const float projected = radius * mu;
    const float discriminant = projected * projected +
                               (atmosphere_top_km - radius) *
                                   (atmosphere_top_km + radius);
    return max(-projected + sqrt(max(discriminant, 0.0)), 0.0);
}

float3 atmosphere_light_transmittance(float3 origin, float3 direction) {
    const float radius = length(origin);
    const float mu = dot(origin, direction) / radius;
    if (atmosphere_ground_distance(radius, mu) >= 0.0) {
        return float3(0.0, 0.0, 0.0);
    }
    const float step =
        atmosphere_top_distance(radius, mu) / float(atmosphere_light_steps);
    float3 depth = float3(0.0, 0.0, 0.0);
    for (uint index = 0u; index < atmosphere_light_steps; ++index) {
        const float3 p = origin + direction * (step * (float(index) + 0.5));
        depth += atmosphere_extinction(
                     atmosphere_density(length(p) - atmosphere_ground_km)) *
                 step;
    }
    return exp(-depth);
}

float atmosphere_rayleigh_phase(float mu) {
    return 3.0 / (16.0 * atmosphere_pi) * (1.0 + mu * mu);
}

float atmosphere_mie_phase(float mu) {
    const float g = atmosphere_mie_g;
    const float g2 = g * g;
    const float denominator = 1.0 + g2 - 2.0 * g * mu;
    return 3.0 / (8.0 * atmosphere_pi) * (1.0 - g2) * (1.0 + mu * mu) /
           ((2.0 + g2) * denominator * sqrt(denominator));
}

float3 atmosphere_ground_irradiance(float3 position) {
    const float3 normal = normalize(position);
    float3 irradiance = float3(0.0, 0.0, 0.0);
    for (uint i = 0u; i < frame.sky_light_count; ++i) {
        const float3 direction = frame.sky_light_direction[i].xyz;
        const float cosine = dot(normal, direction);
        if (cosine > 0.0) {
            irradiance += frame.sky_light_radiance[i].rgb *
                          atmosphere_light_transmittance(position, direction) *
                          cosine;
        }
    }
    return irradiance;
}

AtmosphereView atmosphere_view(float3 direction) {
    const float3 origin =
        float3(0.0, atmosphere_ground_km + frame.sky_altitude, 0.0);
    const float radius = origin.y;
    const float mu = direction.y;
    const float ground = atmosphere_ground_distance(radius, mu);
    const bool hits_ground = ground >= 0.0;
    const float distance =
        hits_ground ? ground : atmosphere_top_distance(radius, mu);
    AtmosphereView view;
    view.radiance = float3(0.0, 0.0, 0.0);
    view.transmittance = float3(1.0, 1.0, 1.0);
    float previous = 0.0;
    for (uint index = 0u; index < atmosphere_view_steps; ++index) {
        const float u = float(index + 1u) / float(atmosphere_view_steps);
        const float t = distance * u * u;
        const float step = t - previous;
        const float3 p = origin + direction * (previous + step * 0.5);
        previous = t;
        const AtmosphereDensity density =
            atmosphere_density(length(p) - atmosphere_ground_km);
        const float3 extinction = atmosphere_extinction(density);
        float3 scattering = float3(0.0, 0.0, 0.0);
        for (uint i = 0u; i < frame.sky_light_count; ++i) {
            const float3 light_direction = frame.sky_light_direction[i].xyz;
            const float cosine = dot(direction, light_direction);
            const float3 lit =
                frame.sky_light_radiance[i].rgb *
                atmosphere_light_transmittance(p, light_direction);
            scattering +=
                lit * (atmosphere_rayleigh_scattering *
                           (density.rayleigh * atmosphere_rayleigh_phase(cosine)) +
                       atmosphere_mie_scattering * frame.sky_haze * density.mie *
                           atmosphere_mie_phase(cosine));
        }
        const float3 step_transmittance = exp(-extinction * step);
        view.radiance += view.transmittance * scattering *
                         (1.0 - step_transmittance) / max(extinction, 1e-9);
        view.transmittance *= step_transmittance;
    }
    view.radiance *= atmosphere_sky_gain;
    if (hits_ground) {
        const float3 p = origin + direction * distance;
        view.radiance += view.transmittance * frame.sky_ground *
                         atmosphere_ground_irradiance(p) / atmosphere_pi;
        view.transmittance = float3(0.0, 0.0, 0.0);
    }
    return view;
}

#endif
