#ifndef VOXEL_WORLD_TRACE_HLSLI
#define VOXEL_WORLD_TRACE_HLSLI

#include "frame.hlsli"
#include "trace.hlsli"


int world_empty_block(int3 cell) {
    if (world_occupancy[3][uint3(cell >> 4)] == 0u) {
        return 16;
    }
    if (world_occupancy[2][uint3(cell >> 3)] == 0u) {
        return 8;
    }
    if (world_occupancy[1][uint3(cell >> 2)] == 0u) {
        return 4;
    }
    if (world_occupancy[0][uint3(cell >> 1)] == 0u) {
        return 2;
    }
    return 0;
}

bool grid_trace_any(uint g, float3 origin, float3 direction, float t_max) {
    Hit hit;
    hit.t = t_max;
    hit.grid = g;
    hit.material = 0u;
    hit.face = 0u;
    return trace_grid(g, origin, direction, t_max, 0.0, hit);
}


bool fallback_trace(float3 origin, float3 self_origin, float3 direction,
                    float t_max, uint self_grid, bool any_hit,
                    inout Hit closest) {
    const uint3 dims = uint3(fallback_grids[0], fallback_grids[1], fallback_grids[2]);
    const float cell = asfloat(fallback_grids[3]);
    const float3 low = float3(asfloat(fallback_grids[4]), asfloat(fallback_grids[5]),
                              asfloat(fallback_grids[6]));
    const float3 dir = direction + float3(direction == 0.0) * 1e-6;
    const float3 inv = 1.0 / dir;
    const float3 o = (origin - low) / cell;
    const float3 bounds = float3(dims);
    const float3 t_lower = -o * inv;
    const float3 t_upper = (bounds - o) * inv;
    const float3 t_near = min(t_lower, t_upper);
    const float3 t_far = max(t_lower, t_upper);
    const float t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    const float t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_max / cell));
    if (t_entry >= t_exit) {
        return false;
    }
    const int3 step_dir = int3(sign(dir));
    const float3 t_delta = abs(inv);
    int3 c = clamp(int3(floor(o + dir * t_entry)), int3(0, 0, 0),
                   int3(dims) - 1);
    float3 t_next = (float3(c) + max(float3(step_dir), 0.0) - o) * inv;
    uint4 tested = uint4(no_grid, no_grid, no_grid, no_grid);
    bool found = false;
    const uint max_cells = dims.x + dims.y + dims.z + 3u;
    for (uint i = 0u; i < max_cells; ++i) {
        const uint entry = fallback_header_words +
                           2u * ((uint(c.z) * dims.y + uint(c.y)) * dims.x + uint(c.x));
        const uint offset = fallback_grids[entry];
        const uint count = fallback_grids[entry + 1u];
        for (uint k = 0u; k < count; ++k) {
            const uint g = fallback_grids[offset + k];
            if (any(tested == g)) {
                continue;
            }
            tested = uint4(g, tested.xyz);
            const float3 from = g == self_grid ? self_origin : origin;
            if (any_hit) {
                if (grid_trace_any(g, from, direction, t_max)) {
                    return true;
                }
            } else {
                Hit hit;
                hit.t = closest.t;
                hit.grid = g;
                hit.material = 0u;
                hit.face = 0u;
                if (trace_grid(g, from, direction, closest.t, 0.0, hit)) {
                    closest = hit;
                    found = true;
                }
            }
        }
        int axis = 2;
        if (t_next.x < t_next.y && t_next.x < t_next.z) {
            axis = 0;
        } else if (t_next.y < t_next.z) {
            axis = 1;
        }
        if (found && closest.t <= t_next[axis] * cell) {
            break;
        }
        if (t_next[axis] >= t_exit) {
            break;
        }
        c[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        if (c[axis] < 0 || c[axis] >= int(dims[axis])) {
            break;
        }
    }
    return found;
}

bool world_trace_volume_hit(float3 origin, float3 self_origin,
                            float3 direction, float t_max, uint self_grid,
                            out Hit closest) {
    closest.t = t_max;
    closest.grid = no_grid;
    closest.material = 0u;
    closest.face = 0u;
    const float3 bounds = float3(frame.world_dims);
    const float3 dir = direction + float3(direction == 0.0) * 1e-6;
    const float3 o = (origin - frame.world_origin) / frame.voxel_size;
    const float t_limit = t_max / frame.voxel_size;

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

    const int3 step_dir = int3(sign(dir));
    const float3 t_delta = abs(inv);

    float t = t_entry;
    int3 cell =
        clamp(int3(floor(o + dir * t_entry)), int3(0, 0, 0), int3(bounds) - 1);
    float3 t_next = (float3(cell) + max(float3(step_dir), 0.0) - o) * inv;

    uint4 clear_ids = uint4(no_grid, no_grid, no_grid, no_grid);
    const uint max_steps =
        frame.world_dims.x + frame.world_dims.y + frame.world_dims.z;
    for (uint i = 0u; i < max_steps; ++i) {
        ++trace_steps;
        if (t >= t_exit) {
            return false;
        }

        const int block = world_empty_block(cell);
        if (block == 0) {
            const uint id = world_ids[uint3(cell)];
            if (id != 0u) {
                const uint g = id - 1u;
                if (!any(clear_ids == g)) {
                    const float3 from = g == self_grid ? self_origin : origin;
                    Hit hit;
                    hit.t = t_max;
                    hit.grid = g;
                    hit.material = 0u;
                    hit.face = 0u;
                    if (trace_grid(g, from, direction, t_max, 0.0, hit)) {
                        closest = hit;
                        return true;
                    }
                    clear_ids = uint4(g, clear_ids.xyz);
                }
            }
        } else {
            const float3 lo = float3((cell / block) * block);
            const float3 hi = lo + float(block);
            const float3 t_lo = (lo - o) * inv;
            const float3 t_hi = (hi - o) * inv;
            const float3 t_out = max(t_lo, t_hi);
            const float block_exit = min(min(t_out.x, t_out.y), t_out.z) + 1e-4;
            if (block_exit > t) {
                t = block_exit;
                if (t >= t_exit) {
                    return false;
                }
                const float3 p = o + dir * t;
                cell = int3(floor(p));
                if (any(cell < 0) || any(cell >= int3(bounds))) {
                    return false;
                }
                t_next = (float3(cell) + max(float3(step_dir), 0.0) - o) * inv;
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
        cell[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        if (cell[axis] < 0 || cell[axis] >= int(bounds[axis])) {
            return false;
        }
    }
    return false;
}

bool world_trace_volume_any(float3 origin, float3 self_origin,
                            float3 direction, float t_max, uint self_grid) {
    Hit hit;
    return world_trace_volume_hit(origin, self_origin, direction, t_max,
                                  self_grid, hit);
}

bool world_trace_closest(float3 origin, float3 direction, float t_max,
                         out Hit closest) {
    closest.t = t_max;
    closest.grid = no_grid;
    closest.material = 0u;
    closest.face = 0u;
    if (frame.world_enabled == 0u) {
        return false;
    }
    bool found = world_trace_volume_hit(origin, origin, direction, t_max,
                                        no_grid, closest);
    if (frame.fallback_grid_count != 0u &&
        fallback_trace(origin, origin, direction, closest.t, no_grid, false,
                       closest)) {
        found = true;
    }
    return found;
}

bool world_trace_first(float3 origin, float3 direction, float t_max,
                       out float t_hit) {
    Hit hit;
    const bool found = world_trace_closest(origin, direction, t_max, hit);
    t_hit = hit.t;
    return found;
}

bool world_trace_any(float3 origin, float3 self_origin, float3 direction,
                     float t_max, uint self_grid) {
    if (frame.world_enabled == 0u) {
        return false;
    }
    if (world_trace_volume_any(origin, self_origin, direction, t_max,
                               self_grid)) {
        return true;
    }
    if (frame.fallback_grid_count != 0u) {
        Hit unused;
        unused.t = t_max;
        return fallback_trace(origin, self_origin, direction, t_max, self_grid,
                              true, unused);
    }
    return false;
}

#endif
