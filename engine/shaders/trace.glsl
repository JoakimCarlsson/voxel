#ifndef VOXEL_TRACE_GLSL
#define VOXEL_TRACE_GLSL

#include "frame.glsl"

struct Hit {
    float t;
    uint grid;
    uint material;
    uint face;
};

uint material_at(GridRecord rec, ivec3 cell) {
    const uint index = uint(cell.x) +
                       rec.dims.x * (uint(cell.y) + rec.dims.y * uint(cell.z));
    const uint word = voxels[rec.voxel_word_offset + (index >> 2)];
    return (word >> ((index & 3u) * 8u)) & 0xFFu;
}

uint face_of(int axis, int step) {
    return uint(axis) * 2u + (step > 0 ? 1u : 0u);
}

bool trace_grid(uint g, vec3 origin, vec3 direction, float t_max, inout Hit hit) {
    const GridRecord rec = grids[g];
    const vec3 local_direction = world_to_grid(rec, direction);
    vec3 dir = local_direction + vec3(equal(local_direction, vec3(0.0))) * 1e-6;
    const vec3 o = world_to_grid(rec, origin - rec.origin) / frame.voxel_size;
    const float t_limit = t_max / frame.voxel_size;
    const vec3 bounds = vec3(rec.dims);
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

    const vec3 entry = o + dir * t_entry;
    ivec3 cell = clamp(ivec3(floor(entry)), ivec3(0), ivec3(bounds) - 1);
    const ivec3 step = ivec3(sign(dir));
    const vec3 t_delta = abs(inv);
    const vec3 next_boundary = vec3(cell) + max(vec3(step), vec3(0.0));
    vec3 t_next = (next_boundary - o) * inv;

    uint face = 0u;
    if (t_entry > 0.0) {
        if (t_near.x >= t_near.y && t_near.x >= t_near.z) {
            face = face_of(0, step.x);
        } else if (t_near.y >= t_near.z) {
            face = face_of(1, step.y);
        } else {
            face = face_of(2, step.z);
        }
    }

    float t = t_entry;
    const uint max_steps = rec.dims.x + rec.dims.y + rec.dims.z;
    for (uint i = 0u; i <= max_steps; ++i) {
        if (t >= t_limit) {
            return false;
        }
        const uint material = material_at(rec, cell);
        if (material != 0u) {
            hit.t = t * frame.voxel_size;
            hit.grid = g;
            hit.material = material;
            hit.face = face;
            return true;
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
        face = face_of(axis, step[axis]);
        if (cell[axis] < 0 || cell[axis] >= int(rec.dims[axis])) {
            return false;
        }
    }
    return false;
}

bool trace_closest(vec3 origin, vec3 direction, float t_max, out Hit hit) {
    hit.t = t_max;
    hit.grid = 0u;
    hit.material = 0u;
    hit.face = 0u;
    bool found = false;
    for (uint g = 0u; g < frame.grid_count; ++g) {
        if (trace_grid(g, origin, direction, hit.t, hit)) {
            found = true;
        }
    }
    return found;
}

bool trace_any(vec3 origin, vec3 direction, float t_max) {
    Hit hit;
    hit.t = t_max;
    for (uint g = 0u; g < frame.grid_count; ++g) {
        if (trace_grid(g, origin, direction, t_max, hit)) {
            return true;
        }
    }
    return false;
}

#endif
