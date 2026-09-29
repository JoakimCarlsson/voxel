#ifndef VOXEL_TRACE_HLSLI
#define VOXEL_TRACE_HLSLI

#include "frame.hlsli"

static uint trace_steps = 0u;

struct Hit {
    float t;
    uint grid;
    uint material;
    uint face;
};

uint material_at(GridRecord rec, int3 cell) {
    const uint index = uint(cell.x) +
                       rec.dims.x * (uint(cell.y) + rec.dims.y * uint(cell.z));
    const uint word = voxels[rec.voxel_word_offset + (index >> 2)];
    return (word >> ((index & 3u) * 8u)) & 0xFFu;
}

uint face_of(int axis, int step_sign) {
    return uint(axis) * 2u + (step_sign > 0 ? 1u : 0u);
}

bool occupancy_bit(uint base, uint3 extent, uint3 index) {
    const uint bit = index.x + extent.x * (index.y + extent.y * index.z);
    return ((voxels[base + (bit >> 5u)] >> (bit & 31u)) & 1u) != 0u;
}

bool trace_grid(uint g, float3 origin, float3 direction, float t_max,
                float transmission_threshold, inout Hit hit) {
    const GridRecord rec = grids[g];
    const float3 local_direction = world_to_grid(rec, direction);
    const float3 dir = local_direction + float3(local_direction == 0.0) * 1e-6;
    const float3 o = world_to_grid(rec, origin - rec.origin) / frame.voxel_size;
    const float t_limit = t_max / frame.voxel_size;
    const float3 bounds = float3(rec.dims);
    const float3 inv = 1.0 / dir;
    const float3 t_lower = -o * inv;
    const float3 t_upper = (bounds - o) * inv;
    const float3 t_near = min(t_lower, t_upper);
    const float3 t_far = max(t_lower, t_upper);
    const float t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    const float t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_limit));
    if (t_entry >= t_exit) {
        return false;
    }

    const float3 entry = o + dir * t_entry;
    int3 cell = clamp(int3(floor(entry)), int3(0, 0, 0), int3(bounds) - 1);
    const int3 step_dir = int3(sign(dir));
    const float3 t_delta = abs(inv);
    const float3 next_boundary = float3(cell) + max(float3(step_dir), 0.0);
    float3 t_next = (next_boundary - o) * inv;

    uint face = 0u;
    if (t_entry > 0.0) {
        if (t_near.x >= t_near.y && t_near.x >= t_near.z) {
            face = face_of(0, step_dir.x);
        } else if (t_near.y >= t_near.z) {
            face = face_of(1, step_dir.y);
        } else {
            face = face_of(2, step_dir.z);
        }
    }

    const uint brick_base =
        rec.voxel_word_offset + ((rec.dims.x * rec.dims.y * rec.dims.z + 3u) >> 2u);
    const uint3 brick_extent = (rec.dims + 3u) >> 2u;
    const uint3 block_extent = (rec.dims + 15u) >> 4u;
    const uint block_base =
        brick_base +
        ((brick_extent.x * brick_extent.y * brick_extent.z + 31u) >> 5u);

    int3 checked_brick = int3(-1, -1, -1);
    float t = t_entry;
    const uint max_steps = rec.dims.x + rec.dims.y + rec.dims.z;
    for (uint i = 0u; i <= max_steps; ++i) {
        ++trace_steps;
        if (t >= t_limit) {
            return false;
        }
        int skip = 0;
        const int3 brick = cell >> 2;
        if (any(brick != checked_brick)) {
            checked_brick = brick;
            if (!occupancy_bit(brick_base, brick_extent, uint3(brick))) {
                skip = occupancy_bit(block_base, block_extent, uint3(cell >> 4))
                           ? 4
                           : 16;
            }
        }
        if (skip != 0) {
            const float3 lo = float3(cell & ~(skip - 1));
            const float3 hi = lo + float(skip);
            const float3 t_out = max((lo - o) * inv, (hi - o) * inv);
            int exit_axis = 2;
            if (t_out.x < t_out.y && t_out.x < t_out.z) {
                exit_axis = 0;
            } else if (t_out.y < t_out.z) {
                exit_axis = 1;
            }
            const float exit_t = t_out[exit_axis];
            if (exit_t > t) {
                t = exit_t;
                if (t >= t_limit) {
                    return false;
                }
                cell = int3(floor(o + dir * t));
                cell[exit_axis] = step_dir[exit_axis] > 0
                                      ? int(hi[exit_axis])
                                      : int(lo[exit_axis]) - 1;
                if (any(cell < 0) || any(cell >= int3(bounds))) {
                    return false;
                }
                t_next = (float3(cell) + max(float3(step_dir), 0.0) - o) * inv;
                face = face_of(exit_axis, step_dir[exit_axis]);
                continue;
            }
        }
        const uint material = material_at(rec, cell);
        if (material != 0u &&
            palette_surface(rec.palette_offset, material).b <=
                transmission_threshold) {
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
        cell[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        face = face_of(axis, step_dir[axis]);
        if (cell[axis] < 0 || cell[axis] >= int(rec.dims[axis])) {
            return false;
        }
    }
    return false;
}

#endif
