#ifndef VOXEL_WORLD_TRACE_GLSL
#define VOXEL_WORLD_TRACE_GLSL

#include "frame.glsl"

bool world_solid(ivec3 cell) {
    const uint bits = imageLoad(world_level0, cell >> 1).x;
    const uint bit = uint(cell.x & 1) | (uint(cell.y & 1) << 1u) |
                     (uint(cell.z & 1) << 2u);
    return (bits & (1u << bit)) != 0u;
}

int world_empty_block(ivec3 cell) {
    if (imageLoad(world_level2, cell >> 3).x == 0u) {
        return 8;
    }
    if (imageLoad(world_level1, cell >> 2).x == 0u) {
        return 4;
    }
    if (imageLoad(world_level0, cell >> 1).x == 0u) {
        return 2;
    }
    return 0;
}

bool world_trace_any(vec3 origin, vec3 direction, float t_max) {
    if (frame.world_enabled == 0u) {
        return false;
    }
    const vec3 bounds = vec3(frame.world_dims);
    const vec3 dir = direction + vec3(equal(direction, vec3(0.0))) * 1e-6;
    const vec3 o = (origin - frame.world_origin) / frame.voxel_size;
    const float t_limit = t_max / frame.voxel_size;

    const vec3 inv = 1.0 / dir;
    const vec3 t_lower = -o * inv;
    const vec3 t_upper = (bounds - o) * inv;
    const vec3 t_near = min(t_lower, t_upper);
    const vec3 t_far = max(t_lower, t_upper);
    const float t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    const float t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_limit));
    if (t_entry >= t_exit) {
        return false;
    }

    const ivec3 step = ivec3(sign(dir));
    const vec3 t_delta = abs(inv);

    float t = t_entry;
    ivec3 cell = clamp(ivec3(floor(o + dir * t_entry)), ivec3(0),
                       ivec3(bounds) - 1);
    vec3 t_next =
        (vec3(cell) + max(vec3(step), vec3(0.0)) - o) * inv;

    const uint max_steps =
        uint(frame.world_dims.x + frame.world_dims.y + frame.world_dims.z);
    for (uint i = 0u; i < max_steps; ++i) {
        if (t >= t_exit) {
            return false;
        }

        const int block = world_empty_block(cell);
        if (block == 0) {
            if (world_solid(cell)) {
                return true;
            }
        } else {
            const vec3 lo = vec3((cell / block) * block);
            const vec3 hi = lo + float(block);
            const vec3 t_lo = (lo - o) * inv;
            const vec3 t_hi = (hi - o) * inv;
            const vec3 t_out = max(t_lo, t_hi);
            const float block_exit =
                min(min(t_out.x, t_out.y), t_out.z) + 1e-4;
            if (block_exit > t) {
                t = block_exit;
                if (t >= t_exit) {
                    return false;
                }
                const vec3 p = o + dir * t;
                cell = ivec3(floor(p));
                if (any(lessThan(cell, ivec3(0))) ||
                    any(greaterThanEqual(cell, ivec3(bounds)))) {
                    return false;
                }
                t_next = (vec3(cell) + max(vec3(step), vec3(0.0)) - o) * inv;
                continue;
            }
        }

        int axis = 2;
        if (t_next.x < t_next.y && t_next.x < t_next.z) {
            axis = 0;
        } else if (t_next.y < t_next.z) {
            axis = 1;
        }
        t = t_next[axis];
        cell[axis] += step[axis];
        t_next[axis] += t_delta[axis];
        if (cell[axis] < 0 || cell[axis] >= int(bounds[axis])) {
            return false;
        }
    }
    return false;
}

#endif
