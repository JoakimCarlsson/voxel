#ifndef VOXEL_WEATHER_HLSLI
#define VOXEL_WEATHER_HLSLI

#include "frame.hlsli"

static const uint precipitation_snow = 1u;
static const float exposure_tolerance = 0.06;
static const uint shelter_path_steps = 96u;
static const float snow_side_threshold = 0.55;
static const float puddle_darkening = 0.55;
static const float wet_gloss = 0.1;
static const float wet_darkening = 0.5;

uint weather_hash(uint value) {
    value ^= value >> 16u;
    value *= 0x7feb352du;
    value ^= value >> 15u;
    value *= 0x846ca68bu;
    value ^= value >> 16u;
    return value;
}

float weather_unit(uint value) {
    return float(weather_hash(value) >> 8u) / 16777216.0;
}

float weather_unit3(int3 cell, uint salt) {
    return weather_unit(uint(cell.x) * 73856093u ^ uint(cell.y) * 19349663u ^
                        uint(cell.z) * 83492791u ^ weather_hash(salt));
}

float weather_noise2(float2 p) {
    const int2 cell = int2(floor(p));
    const float2 f = p - float2(cell);
    const float2 u = f * f * (3.0 - 2.0 * f);
    const float a = weather_unit3(int3(cell, 0), 11u);
    const float b = weather_unit3(int3(cell + int2(1, 0), 0), 11u);
    const float c = weather_unit3(int3(cell + int2(0, 1), 0), 11u);
    const float d = weather_unit3(int3(cell + int2(1, 1), 0), 11u);
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

float weather_cover_height(float2 xz) {
    const float texel = frame.shelter_extent / float(weather_cover_size);
    const float2 coord = (xz - frame.shelter_origin) / texel;
    if (any(coord < 0.0) || any(coord >= float(weather_cover_size))) {
        return no_cover_height;
    }
    return weather_cover_map[int2(coord)];
}

/**
 * Whether anything in the cover map lies on the path a falling particle took
 * to reach position, found by marching back up along its velocity one cover
 * texel at a time so a steep wind slant cannot step over a wall.
 */
bool weather_sheltered_along(float3 position, float3 velocity) {
    const float3 upwind = -normalize(velocity);
    const float texel = frame.shelter_extent / float(weather_cover_size);
    for (uint step = 0u; step < shelter_path_steps; ++step) {
        const float3 probe = position + upwind * (texel * float(step));
        if (probe.y < weather_cover_height(probe.xz) - exposure_tolerance) {
            return true;
        }
    }
    return false;
}

float weather_exposure(float3 position, float3 normal) {
    const float3 probe = position + normal * 0.12;
    return probe.y >= weather_cover_height(probe.xz) - exposure_tolerance ? 1.0
                                                                          : 0.0;
}

struct SurfaceWeatherIn {
    float3 position;
    float3 normal;
    int3 voxel;
    float transmission;
};

void apply_surface_weather(SurfaceWeatherIn surface, inout float4 albedo,
                           inout float2 material) {
    if ((frame.weather_flags & weather_flag_surface) == 0u) {
        return;
    }
    const float exposed = weather_exposure(surface.position, surface.normal);
    const float roughness = material.x;
    const float metallic = material.y;
    const float porosity = (1.0 - metallic) * saturate(roughness * 1.25);
    const bool top = surface.normal.y > 0.7;

    float wet = frame.wetness * lerp(frame.sheltered_wetness, 1.0, exposed);
    if (top && exposed > 0.5 && frame.puddles > 0.0) {
        const float noise = 0.65 * weather_noise2(surface.position.xz * 0.5) +
                            0.35 * weather_noise2(surface.position.xz * 1.7);
        const float threshold = 1.0 - frame.puddles * 0.75;
        const float puddle = smoothstep(threshold, threshold + 0.06, noise);
        if (puddle > 0.0) {
            wet = max(wet, puddle);
            albedo.rgb *= lerp(1.0, puddle_darkening, puddle);
            material.x = lerp(material.x, 0.02, puddle);
        }
    }
    if (wet > 0.0) {
        albedo.rgb *= lerp(1.0, wet_darkening, wet * porosity);
        material.x = lerp(material.x, min(material.x, wet_gloss), wet * 0.85);
    }

    if (frame.snow_amount > 0.0 && exposed > 0.5 && surface.transmission <= 0.0 &&
        albedo.a < 0.5 && surface.normal.y > -0.3) {
        const float patch = weather_noise2(surface.position.xz * 0.35 + surface.position.y * 0.7);
        const float chance = 0.65 * patch + 0.35 * weather_unit3(surface.voxel, 97u);
        const float covered_top = top ? step(chance, frame.snow_amount * 1.25)
                                      : 0.0;
        const float covered_side =
            step(chance, (frame.snow_amount - snow_side_threshold) * 1.6);
        const float covered = max(covered_top, covered_side);
        if (covered > 0.0) {
            const float shade = 0.94 + 0.06 * weather_unit3(surface.voxel, 131u);
            albedo = float4(frame.snow_color * shade, 0.0);
            material = float2(0.85, 0.0);
        }
    }
}

#endif
