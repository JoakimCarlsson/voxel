#ifndef VOXEL_SKY_HLSLI
#define VOXEL_SKY_HLSLI

#include "atmosphere.hlsli"
#include "frame.hlsli"

static const float star_cells = 160.0;
static const float star_density = 0.025;
static const float star_sigma = 0.0007;

float3 gradient_sky(float3 direction) {
    const float t = direction.y;
    float3 color;
    if (t >= 0.0) {
        color = lerp(frame.sky_horizon, frame.sky_top, pow(t, 0.35));
    } else {
        color = lerp(frame.sky_horizon, frame.sky_ground, pow(-t, 0.35));
    }
    return color * frame.sky_energy;
}

float sky_disc(uint index, float3 direction) {
    const float radius = max(frame.sky_light_direction[index].w, 0.002);
    const float cos_angle = dot(direction, frame.sky_light_direction[index].xyz);
    return smoothstep(cos(radius * 1.5 + 0.002), cos(radius), cos_angle);
}

uint star_hash(int3 cell) {
    uint h = uint(cell.x) * 73856093u ^ uint(cell.y) * 19349663u ^
             uint(cell.z) * 83492791u;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return h;
}

float star_unit(uint h) {
    return float(h >> 8u) / 16777216.0;
}

float3 star_field(float3 direction) {
    const float3 axis = frame.star_axis;
    const float3 rotated =
        direction * frame.star_rotation_cos +
        cross(axis, direction) * frame.star_rotation_sin +
        axis * (dot(axis, direction) * (1.0 - frame.star_rotation_cos));
    const float3 p = rotated * star_cells;
    const int3 base = int3(floor(p));
    float3 sum = float3(0.0, 0.0, 0.0);
    for (int z = -1; z <= 1; ++z) {
        for (int y = -1; y <= 1; ++y) {
            for (int x = -1; x <= 1; ++x) {
                const int3 cell = base + int3(x, y, z);
                uint h = star_hash(cell);
                if (star_unit(h) > star_density) {
                    continue;
                }
                h = star_hash(int3(h, cell.x, cell.y));
                const float3 jitter =
                    float3(star_unit(h), star_unit(h * 747796405u),
                           star_unit(h * 2891336453u));
                const float3 centre = float3(cell) + 0.2 + 0.6 * jitter;
                if (abs(length(centre) - star_cells) > 0.5) {
                    continue;
                }
                const float3 star = normalize(centre);
                const float distance_sq = dot(rotated - star, rotated - star);
                const float brightness = star_unit(h * 3266489917u);
                const float magnitude = 0.03 + 6.0 * pow(brightness, 24.0);
                const float3 tint = lerp(float3(1.0, 0.78, 0.6),
                                         float3(0.7, 0.8, 1.0), jitter.x);
                sum += tint * magnitude *
                       exp(-distance_sq / (2.0 * star_sigma * star_sigma));
            }
        }
    }
    return sum * frame.star_energy;
}

struct SkyParts {
    float3 scattered;
    float3 space;
};

SkyParts sky_parts(float3 direction) {
    SkyParts parts;
    float3 transmittance = float3(1.0, 1.0, 1.0);
    if (frame.sky_model == sky_model_physical) {
        const AtmosphereView view = atmosphere_view(direction);
        parts.scattered = view.radiance * frame.sky_energy;
        transmittance = view.transmittance;
    } else {
        parts.scattered = gradient_sky(direction);
    }
    float3 space = float3(0.0, 0.0, 0.0);
    for (uint i = 0u; i < frame.sky_light_count; ++i) {
        space += frame.sky_light_radiance[i].rgb * sky_disc(i, direction);
    }
    if (frame.star_energy > 0.0) {
        space += star_field(direction);
    }
    parts.space = space * transmittance;
    return parts;
}

float3 sky(float3 direction) {
    const SkyParts parts = sky_parts(direction);
    return parts.scattered + parts.space;
}

#endif
