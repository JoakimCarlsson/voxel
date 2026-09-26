#ifndef VOXEL_PARTICLE_VOLUME_HLSLI
#define VOXEL_PARTICLE_VOLUME_HLSLI

#include "frame.hlsli"

static const uint particle_volume_steps = 48u;

bool particle_volume_present() {
    return frame.volume_dims.x != 0u;
}

float particle_density_cell(int3 cell) {
    if (any(cell < 0) || any(cell >= int3(frame.volume_dims))) {
        return 0.0;
    }
    const uint3 dims = frame.volume_dims;
    return particle_density[uint(cell.x) + dims.x * (uint(cell.y) + dims.y * uint(cell.z))];
}

float particle_density_at(float3 p) {
    const float3 g = (p - frame.volume_origin) / frame.volume_cell;
    const int3 base = int3(floor(g));
    const float3 f = g - float3(base);
    float sum = 0.0;
    for (uint corner = 0u; corner < 8u; ++corner) {
        const int3 offset = int3(corner & 1u, (corner >> 1u) & 1u, (corner >> 2u) & 1u);
        const float3 w = lerp(1.0 - f, f, float3(offset));
        sum += particle_density_cell(base + offset) * w.x * w.y * w.z;
    }
    return sum;
}

float particle_transmittance(float3 p, float3 direction, float t_max, float start) {
    if (!particle_volume_present()) {
        return 1.0;
    }
    const float cell = frame.volume_cell;
    const float3 low = frame.volume_origin;
    const float3 high = low + float3(frame.volume_dims - 1u) * cell;
    const float3 dir = direction + float3(direction == 0.0) * 1e-6;
    const float3 inv = 1.0 / dir;
    const float3 t0 = (low - p) * inv;
    const float3 t1 = (high - p) * inv;
    const float3 near_t = min(t0, t1);
    const float3 far_t = max(t0, t1);
    const float t_enter = max(max(max(near_t.x, near_t.y), near_t.z), start);
    const float t_exit = min(min(min(far_t.x, far_t.y), far_t.z), t_max);
    if (t_enter >= t_exit) {
        return 1.0;
    }
    float optical = 0.0;
    float t = t_enter + cell * 0.5;
    for (uint i = 0u; i < particle_volume_steps && t < t_exit; ++i) {
        optical += particle_density_at(p + direction * t);
        t += cell;
    }
    return exp(-optical * cell);
}

static const uint particle_coarse_steps = 12u;

float particle_transmittance_coarse(float3 p, float3 direction, float t_max) {
    if (!particle_volume_present()) {
        return 1.0;
    }
    const float stride = frame.volume_cell * 2.0;
    const float3 low = frame.volume_origin;
    const float3 high = low + float3(frame.volume_dims - 1u) * frame.volume_cell;
    const float3 dir = direction + float3(direction == 0.0) * 1e-6;
    const float3 inv = 1.0 / dir;
    const float3 t0 = (low - p) * inv;
    const float3 t1 = (high - p) * inv;
    const float t_enter = max(max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z)), 0.0);
    const float t_exit = min(min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z)), t_max);
    if (t_enter >= t_exit) {
        return 1.0;
    }
    float optical = 0.0;
    float t = t_enter + stride * 0.5;
    for (uint i = 0u; i < particle_coarse_steps && t < t_exit; ++i) {
        const float3 g = (p + direction * t - frame.volume_origin) / frame.volume_cell;
        optical += particle_density_cell(int3(round(g)));
        t += stride;
    }
    return exp(-optical * stride);
}

#endif
