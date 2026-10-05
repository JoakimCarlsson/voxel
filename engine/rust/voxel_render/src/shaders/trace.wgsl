// Ray traversal of voxel grids: a hierarchical DDA through one grid, and a
// walk through the coarse cell index that lists which grids a cell touches.
// Needs frame.wgsl.

struct Hit {
    t: f32,
    grid: u32,
    material: u32,
    face: u32,
}

fn empty_hit(t: f32, grid: u32) -> Hit {
    return Hit(t, grid, 0u, 0u);
}

fn material_at(rec: GridRecord, cell: vec3<i32>) -> u32 {
    let index = u32(cell.x) + rec.dims.x * (u32(cell.y) + rec.dims.y * u32(cell.z));
    let word = voxels[rec.voxel_word_offset + (index >> 2u)];
    return (word >> ((index & 3u) * 8u)) & 0xFFu;
}

fn face_of(axis: i32, step_sign: i32) -> u32 {
    return u32(axis) * 2u + select(0u, 1u, step_sign > 0);
}

fn occupancy_bit(base: u32, extent: vec3<u32>, index: vec3<u32>) -> bool {
    let bit = index.x + extent.x * (index.y + extent.y * index.z);
    return ((voxels[base + (bit >> 5u)] >> (bit & 31u)) & 1u) != 0u;
}

fn min_axis(v: vec3<f32>) -> i32 {
    if (v.x < v.y && v.x < v.z) {
        return 0;
    }
    if (v.y < v.z) {
        return 1;
    }
    return 2;
}

fn nonzero_direction(direction: vec3<f32>) -> vec3<f32> {
    return select(direction, vec3<f32>(1e-6), direction == vec3<f32>(0.0));
}

// Walks `origin + t * direction` through grid `g` and reports the first voxel
// whose transmission is at most `transmission_threshold`.
fn trace_grid(
    g: u32,
    origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    transmission_threshold: f32,
    hit: ptr<function, Hit>,
) -> bool {
    let rec = grids[g];
    let dir = nonzero_direction(world_to_grid(rec, direction));
    let o = world_to_grid(rec, origin - rec.origin) / frame.voxel_size;
    let t_limit = t_max / frame.voxel_size;
    let bounds = vec3<f32>(rec.dims);
    let inv = 1.0 / dir;
    let t_lower = -o * inv;
    let t_upper = (bounds - o) * inv;
    let t_near = min(t_lower, t_upper);
    let t_far = max(t_lower, t_upper);
    let t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    let t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_limit));
    if (t_entry >= t_exit) {
        return false;
    }

    let entry = o + dir * t_entry;
    var cell = clamp(vec3<i32>(floor(entry)), vec3<i32>(0), vec3<i32>(bounds) - 1);
    let step_dir = vec3<i32>(sign(dir));
    let t_delta = abs(inv);
    var t_next = (vec3<f32>(cell) + max(vec3<f32>(step_dir), vec3<f32>(0.0)) - o) * inv;

    var face = 0u;
    if (t_entry > 0.0) {
        if (t_near.x >= t_near.y && t_near.x >= t_near.z) {
            face = face_of(0, step_dir.x);
        } else if (t_near.y >= t_near.z) {
            face = face_of(1, step_dir.y);
        } else {
            face = face_of(2, step_dir.z);
        }
    }

    let brick_base = rec.voxel_word_offset + ((rec.dims.x * rec.dims.y * rec.dims.z + 3u) >> 2u);
    let brick_extent = (rec.dims + 3u) >> vec3<u32>(2u);
    let block_extent = (rec.dims + 15u) >> vec3<u32>(4u);
    let block_base = brick_base + ((brick_extent.x * brick_extent.y * brick_extent.z + 31u) >> 5u);

    var checked_brick = vec3<i32>(-1);
    var t = t_entry;
    let max_steps = rec.dims.x + rec.dims.y + rec.dims.z;
    for (var i = 0u; i <= max_steps; i++) {
        trace_steps += 1u;
        if (t >= t_limit) {
            return false;
        }
        var skip = 0;
        let brick = cell >> vec3<u32>(2u);
        if (any(brick != checked_brick)) {
            checked_brick = brick;
            if (!occupancy_bit(brick_base, brick_extent, vec3<u32>(brick))) {
                skip = select(16, 4, occupancy_bit(block_base, block_extent, vec3<u32>(cell >> vec3<u32>(4u))));
            }
        }
        if (skip != 0) {
            let lo = vec3<f32>(cell & vec3<i32>(~(skip - 1)));
            let hi = lo + f32(skip);
            let t_out = max((lo - o) * inv, (hi - o) * inv);
            let exit_axis = min_axis(t_out);
            let exit_t = t_out[exit_axis];
            if (exit_t > t) {
                t = exit_t;
                if (t >= t_limit) {
                    return false;
                }
                cell = vec3<i32>(floor(o + dir * t));
                cell[exit_axis] = select(i32(lo[exit_axis]) - 1, i32(hi[exit_axis]), step_dir[exit_axis] > 0);
                if (any(cell < vec3<i32>(0)) || any(cell >= vec3<i32>(bounds))) {
                    return false;
                }
                t_next = (vec3<f32>(cell) + max(vec3<f32>(step_dir), vec3<f32>(0.0)) - o) * inv;
                face = face_of(exit_axis, step_dir[exit_axis]);
                continue;
            }
        }
        let material = material_at(rec, cell);
        if (material != 0u && palette_surface(rec.palette_offset, material).b <= transmission_threshold) {
            (*hit).t = t * frame.voxel_size;
            (*hit).grid = g;
            (*hit).material = material;
            (*hit).face = face;
            return true;
        }
        let axis = min_axis(t_next);
        t = t_next[axis];
        cell[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        face = face_of(axis, step_dir[axis]);
        if (cell[axis] < 0 || cell[axis] >= i32(rec.dims[axis])) {
            return false;
        }
    }
    return false;
}

fn grid_trace_any(g: u32, origin: vec3<f32>, direction: vec3<f32>, t_max: f32) -> bool {
    var hit = empty_hit(t_max, g);
    return trace_grid(g, origin, direction, t_max, 0.0, &hit);
}

// Walks the coarse cell index at word `base` of the index buffer along a ray
// and traces every grid that a visited cell lists.
fn index_trace(
    base: u32,
    origin: vec3<f32>,
    self_origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    self_grid: u32,
    any_hit: bool,
    closest: ptr<function, Hit>,
) -> bool {
    let dims = vec3<u32>(aux_words[base], aux_words[base + 1u], aux_words[base + 2u]);
    let cell = bitcast<f32>(aux_words[base + 3u]);
    let low = vec3<f32>(
        bitcast<f32>(aux_words[base + 4u]),
        bitcast<f32>(aux_words[base + 5u]),
        bitcast<f32>(aux_words[base + 6u]),
    );
    let dir = nonzero_direction(direction);
    let inv = 1.0 / dir;
    let o = (origin - low) / cell;
    let bounds = vec3<f32>(dims);
    let t_lower = -o * inv;
    let t_upper = (bounds - o) * inv;
    let t_near = min(t_lower, t_upper);
    let t_far = max(t_lower, t_upper);
    let t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    let t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_max / cell));
    if (t_entry >= t_exit) {
        return false;
    }
    let step_dir = vec3<i32>(sign(dir));
    let t_delta = abs(inv);
    var c = clamp(vec3<i32>(floor(o + dir * t_entry)), vec3<i32>(0), vec3<i32>(dims) - 1);
    var t_next = (vec3<f32>(c) + max(vec3<f32>(step_dir), vec3<f32>(0.0)) - o) * inv;
    var tested = vec4<u32>(NO_GRID);
    var found = false;
    let max_cells = dims.x + dims.y + dims.z + 3u;
    for (var i = 0u; i < max_cells; i++) {
        let entry = base + FALLBACK_HEADER_WORDS
            + 2u * ((u32(c.z) * dims.y + u32(c.y)) * dims.x + u32(c.x));
        let offset = aux_words[entry];
        let count = aux_words[entry + 1u];
        for (var k = 0u; k < count; k++) {
            let g = aux_words[offset + k];
            if (any(tested == vec4<u32>(g))) {
                continue;
            }
            tested = vec4<u32>(g, tested.xyz);
            let start = select(origin, self_origin, g == self_grid);
            if (any_hit) {
                if (grid_trace_any(g, start, direction, t_max)) {
                    return true;
                }
            } else {
                var hit = empty_hit((*closest).t, g);
                if (trace_grid(g, start, direction, (*closest).t, 0.0, &hit)) {
                    *closest = hit;
                    found = true;
                }
            }
        }
        let axis = min_axis(t_next);
        if (found && (*closest).t <= t_next[axis] * cell) {
            break;
        }
        if (t_next[axis] >= t_exit) {
            break;
        }
        c[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        if (c[axis] < 0 || c[axis] >= i32(dims[axis])) {
            break;
        }
    }
    return found;
}

@group(0) @binding(8) var<storage, read_write> world_cells: array<u32>;

// Steps of the world volume walks since the shader began, counted for the ray statistics.
var<private> trace_steps: u32 = 0u;

fn world_level_extent(level: u32) -> vec3<u32> {
    let step = 2u << level;
    return max((frame.world_dims + (step - 1u)) / step, vec3<u32>(1u));
}

fn world_occupied(level: u32, cell: vec3<i32>) -> bool {
    let extent = world_level_extent(level);
    let c = vec3<u32>(cell);
    return world_cells[frame.world_offsets[level] + c.x + extent.x * (c.y + extent.y * c.z)] != 0u;
}

// The side of the empty block that holds `cell`, or zero when its cell is occupied.
fn world_empty_block(cell: vec3<i32>) -> i32 {
    if (!world_occupied(3u, cell >> vec3<u32>(4u))) {
        return 16;
    }
    if (!world_occupied(2u, cell >> vec3<u32>(3u))) {
        return 8;
    }
    if (!world_occupied(1u, cell >> vec3<u32>(2u))) {
        return 4;
    }
    if (!world_occupied(0u, cell >> vec3<u32>(1u))) {
        return 2;
    }
    return 0;
}

// Walks the world volume along a ray and traces the grid of each occupied
// cell, stopping at the first hit.
fn world_trace_volume_hit(
    origin: vec3<f32>,
    self_origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    self_grid: u32,
    closest: ptr<function, Hit>,
) -> bool {
    *closest = empty_hit(t_max, NO_GRID);
    if (frame.world_dims.x == 0u) {
        return false;
    }
    let bounds = vec3<f32>(frame.world_dims);
    let dir = nonzero_direction(direction);
    let o = (origin - frame.world_origin) / frame.voxel_size;
    let t_limit = t_max / frame.voxel_size;
    let inv = 1.0 / dir;
    let t_lower = -o * inv;
    let t_upper = (bounds - o) * inv;
    let t_near = min(t_lower, t_upper);
    let t_far = max(t_lower, t_upper);
    let t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    let t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_limit));
    if (t_entry >= t_exit) {
        return false;
    }
    let step_dir = vec3<i32>(sign(dir));
    let t_delta = abs(inv);
    var t = t_entry;
    var cell = clamp(vec3<i32>(floor(o + dir * t_entry)), vec3<i32>(0), vec3<i32>(bounds) - 1);
    var t_next = (vec3<f32>(cell) + max(vec3<f32>(step_dir), vec3<f32>(0.0)) - o) * inv;
    var cleared = vec4<u32>(NO_GRID);
    let max_steps = frame.world_dims.x + frame.world_dims.y + frame.world_dims.z;
    for (var i = 0u; i < max_steps; i++) {
        trace_steps += 1u;
        if (t >= t_exit) {
            return false;
        }
        let block = world_empty_block(cell);
        if (block == 0) {
            let c = vec3<u32>(cell);
            let id = world_cells[c.x + frame.world_dims.x * (c.y + frame.world_dims.y * c.z)];
            if (id != 0u) {
                let g = id - 1u;
                if (!any(cleared == vec4<u32>(g))) {
                    let start = select(origin, self_origin, g == self_grid);
                    var hit = empty_hit(t_max, g);
                    if (trace_grid(g, start, direction, t_max, 0.0, &hit)) {
                        *closest = hit;
                        return true;
                    }
                    cleared = vec4<u32>(g, cleared.xyz);
                }
            }
        } else {
            let lo = vec3<f32>((cell / block) * block);
            let hi = lo + f32(block);
            let t_out = max((lo - o) * inv, (hi - o) * inv);
            let block_exit = min(min(t_out.x, t_out.y), t_out.z) + 1e-4;
            if (block_exit > t) {
                t = block_exit;
                if (t >= t_exit) {
                    return false;
                }
                cell = vec3<i32>(floor(o + dir * t));
                if (any(cell < vec3<i32>(0)) || any(cell >= vec3<i32>(bounds))) {
                    return false;
                }
                t_next = (vec3<f32>(cell) + max(vec3<f32>(step_dir), vec3<f32>(0.0)) - o) * inv;
                continue;
            }
        }
        let axis = min_axis(t_next);
        t = t_next[axis];
        cell[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        if (cell[axis] < 0 || cell[axis] >= i32(bounds[axis])) {
            return false;
        }
    }
    return false;
}

// Whether anything lies along the ray; `self_origin` replaces the origin for
// the grid the ray starts on, so it can leave its own surface. Grids inside the
// world volume are found through it and the others through the cell index.
fn world_trace_any(
    origin: vec3<f32>,
    self_origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    self_grid: u32,
) -> bool {
    if (frame.world_enabled == 0u) {
        return false;
    }
    var unused = empty_hit(t_max, NO_GRID);
    if (world_trace_volume_hit(origin, self_origin, direction, t_max, self_grid, &unused)) {
        return true;
    }
    if (frame.fallback_grid_count != 0u) {
        return index_trace(frame.fallback_base, origin, self_origin, direction, t_max, self_grid, true, &unused);
    }
    return false;
}

// The nearest hit along the ray in the volume and the cell index.
fn world_trace_closest(origin: vec3<f32>, direction: vec3<f32>, t_max: f32, closest: ptr<function, Hit>) -> bool {
    *closest = empty_hit(t_max, NO_GRID);
    if (frame.world_enabled == 0u) {
        return false;
    }
    var found = world_trace_volume_hit(origin, origin, direction, t_max, NO_GRID, closest);
    if (frame.fallback_grid_count != 0u
        && index_trace(frame.fallback_base, origin, origin, direction, (*closest).t, NO_GRID, false, closest)) {
        found = true;
    }
    return found;
}

// The distance to the nearest hit along the ray, or `t_max` when nothing is hit.
fn world_trace_first(origin: vec3<f32>, direction: vec3<f32>, t_max: f32, t_hit: ptr<function, f32>) -> bool {
    var hit: Hit;
    let found = world_trace_closest(origin, direction, t_max, &hit);
    *t_hit = hit.t;
    return found;
}

// The nearest voxel with any transmission along the ray, found through the
// index of glass-bearing grids.
fn trace_front_glass(origin: vec3<f32>, direction: vec3<f32>, t_max: f32, glass: ptr<function, Hit>) -> bool {
    *glass = empty_hit(t_max, 0u);
    let base = frame.transmissive_base;
    let dims = vec3<u32>(aux_words[base], aux_words[base + 1u], aux_words[base + 2u]);
    let cell = bitcast<f32>(aux_words[base + 3u]);
    let low = vec3<f32>(
        bitcast<f32>(aux_words[base + 4u]),
        bitcast<f32>(aux_words[base + 5u]),
        bitcast<f32>(aux_words[base + 6u]),
    );
    let dir = nonzero_direction(direction);
    let inv = 1.0 / dir;
    let o = (origin - low) / cell;
    let bounds = vec3<f32>(dims);
    let t_lower = -o * inv;
    let t_upper = (bounds - o) * inv;
    let t_near = min(t_lower, t_upper);
    let t_far = max(t_lower, t_upper);
    let t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    let t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_max / cell));
    if (t_entry >= t_exit) {
        return false;
    }
    let step_dir = vec3<i32>(sign(dir));
    let t_delta = abs(inv);
    var c = clamp(vec3<i32>(floor(o + dir * t_entry)), vec3<i32>(0), vec3<i32>(dims) - 1);
    var t_next = (vec3<f32>(c) + max(vec3<f32>(step_dir), vec3<f32>(0.0)) - o) * inv;
    var tested = vec4<u32>(NO_GRID);
    var found = false;
    let max_cells = dims.x + dims.y + dims.z + 3u;
    for (var i = 0u; i < max_cells; i++) {
        let entry = base + FALLBACK_HEADER_WORDS
            + 2u * ((u32(c.z) * dims.y + u32(c.y)) * dims.x + u32(c.x));
        let offset = aux_words[entry];
        let count = aux_words[entry + 1u];
        for (var k = 0u; k < count; k++) {
            let g = aux_words[offset + k];
            if (any(tested == vec4<u32>(g))) {
                continue;
            }
            tested = vec4<u32>(g, tested.xyz);
            var candidate = empty_hit((*glass).t, g);
            if (!trace_grid(g, origin, direction, (*glass).t, 1.0, &candidate)) {
                continue;
            }
            if (palette_surface(grids[g].palette_offset, candidate.material).b > 0.0) {
                *glass = candidate;
                found = true;
            }
        }
        let axis = min_axis(t_next);
        if (found && (*glass).t <= t_next[axis] * cell) {
            break;
        }
        if (t_next[axis] >= t_exit) {
            break;
        }
        c[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        if (c[axis] < 0 || c[axis] >= i32(dims[axis])) {
            break;
        }
    }
    return found;
}
