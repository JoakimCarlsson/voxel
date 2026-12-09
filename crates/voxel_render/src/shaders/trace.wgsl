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

// Walks `origin + t * direction` through the bricks of grid `g`, four voxels
// a side, and reports the first one that holds a voxel, whatever the voxel
// lets through. The brick the ray starts in is passed over, so a ray leaves
// the surface it starts beside. A ray takes a quarter of the steps of
// `trace_grid` at most and sees the grid up to a brick thicker than it is,
// which suits rays that ask how open a place is and not what exactly they
// hit. The hit names the material of the voxel the ray enters the brick at,
// zero when that voxel is empty.
fn trace_grid_bricks(
    g: u32,
    origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    hit: ptr<function, Hit>,
) -> bool {
    let rec = grids[g];
    let scale = frame.voxel_size * 4.0;
    let dir = nonzero_direction(world_to_grid(rec, direction));
    let o = world_to_grid(rec, origin - rec.origin) / scale;
    let t_limit = t_max / scale;
    let bounds = vec3<f32>(rec.dims) * 0.25;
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

    let brick_extent = (rec.dims + 3u) >> vec3<u32>(2u);
    let block_extent = (rec.dims + 15u) >> vec3<u32>(4u);
    let brick_base = rec.voxel_word_offset + ((rec.dims.x * rec.dims.y * rec.dims.z + 3u) >> 2u);
    let block_base = brick_base + ((brick_extent.x * brick_extent.y * brick_extent.z + 31u) >> 5u);
    let last = vec3<i32>(brick_extent) - 1;
    var cell = clamp(vec3<i32>(floor(o + dir * t_entry)), vec3<i32>(0), last);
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

    var passing = t_entry <= 0.0;
    var t = t_entry;
    let max_steps = brick_extent.x + brick_extent.y + brick_extent.z;
    for (var i = 0u; i <= max_steps; i++) {
        trace_steps += 1u;
        if (t >= t_exit) {
            return false;
        }
        if (!occupancy_bit(block_base, block_extent, vec3<u32>(cell >> vec3<u32>(2u)))) {
            let lo = vec3<f32>(cell & vec3<i32>(~3));
            let t_out = max((lo - o) * inv, (lo + 4.0 - o) * inv);
            let exit_axis = min_axis(t_out);
            if (t_out[exit_axis] > t) {
                t = t_out[exit_axis];
                if (t >= t_exit) {
                    return false;
                }
                cell = vec3<i32>(floor(o + dir * t));
                cell[exit_axis] = select(i32(lo[exit_axis]) - 1, i32(lo[exit_axis]) + 4, step_dir[exit_axis] > 0);
                if (any(cell < vec3<i32>(0)) || any(cell > last)) {
                    return false;
                }
                t_next = (vec3<f32>(cell) + max(vec3<f32>(step_dir), vec3<f32>(0.0)) - o) * inv;
                face = face_of(exit_axis, step_dir[exit_axis]);
                passing = false;
                continue;
            }
        } else if (!passing && occupancy_bit(brick_base, brick_extent, vec3<u32>(cell))) {
            let voxel = clamp(vec3<i32>(floor((o + dir * t) * 4.0 - face_normal(face) * 0.5)), vec3<i32>(0), vec3<i32>(rec.dims) - 1);
            (*hit).t = t * scale;
            (*hit).grid = g;
            (*hit).material = material_at(rec, voxel);
            (*hit).face = face;
            return true;
        }
        passing = false;
        let axis = min_axis(t_next);
        t = t_next[axis];
        cell[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        face = face_of(axis, step_dir[axis]);
        if (cell[axis] < 0 || cell[axis] > last[axis]) {
            return false;
        }
    }
    return false;
}

// The distance along the ray at which it enters the bounds of grid `g`, zero
// when it starts inside them, or a negative number when it does not cross them
// within `t_max`.
fn grid_entry(g: u32, origin: vec3<f32>, direction: vec3<f32>, t_max: f32) -> f32 {
    let rec = grids[g];
    let dir = nonzero_direction(world_to_grid(rec, direction));
    let o = world_to_grid(rec, origin - rec.origin) / frame.voxel_size;
    let inv = 1.0 / dir;
    let t_lower = -o * inv;
    let t_upper = (vec3<f32>(rec.dims) - o) * inv;
    let t_near = min(t_lower, t_upper);
    let t_far = max(t_lower, t_upper);
    let t_entry = max(max(t_near.x, t_near.y), max(t_near.z, 0.0));
    let t_exit = min(min(t_far.x, t_far.y), min(t_far.z, t_max / frame.voxel_size));
    if (t_entry >= t_exit) {
        return -1.0;
    }
    return t_entry * frame.voxel_size;
}

// Walks the coarse cell index at word `base` of the index buffer along a ray
// and traces every grid that a visited cell lists. A grid spans many cells, so
// it is traced in one of them only: the cell the ray enters its bounds in, or
// the first cell of the walk when the ray is inside them by then. The last
// few grids dealt with are remembered, so the cells that list them again skip
// them without finding where the ray enters them. With `any_hit` it stops at
// the first hit it finds, which need not be the nearest, and leaves it in
// `closest`. With `bricks` it walks the bricks of each grid instead of its
// voxels, as `trace_grid_bricks` does.
fn index_trace(
    base: u32,
    origin: vec3<f32>,
    self_origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    self_grid: u32,
    any_hit: bool,
    bricks: bool,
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
    var t_in = t_entry;
    var settled = vec4<u32>(NO_GRID);
    var found = false;
    let max_cells = dims.x + dims.y + dims.z + 3u;
    for (var i = 0u; i < max_cells; i++) {
        let entry = base + FALLBACK_HEADER_WORDS
            + 2u * ((u32(c.z) * dims.y + u32(c.y)) * dims.x + u32(c.x));
        let offset = aux_words[entry];
        let count = aux_words[entry + 1u];
        let axis = min_axis(t_next);
        let t_out = t_next[axis];
        for (var k = 0u; k < count; k++) {
            let g = aux_words[offset + k];
            if (any(settled == vec4<u32>(g))) {
                continue;
            }
            let start = select(origin, self_origin, g == self_grid);
            let entered = grid_entry(g, start, direction, (*closest).t);
            if (entered >= t_out * cell) {
                continue;
            }
            settled = vec4<u32>(g, settled.xyz);
            if (entered < 0.0 || (i != 0u && entered < t_in * cell)) {
                continue;
            }
            var hit = empty_hit((*closest).t, g);
            var struck = false;
            if (bricks) {
                struck = trace_grid_bricks(g, start, direction, (*closest).t, &hit);
            } else {
                struck = trace_grid(g, start, direction, (*closest).t, 0.0, &hit);
            }
            if (struck) {
                *closest = hit;
                if (any_hit) {
                    return true;
                }
                found = true;
            }
        }
        if (found && (*closest).t <= t_out * cell) {
            break;
        }
        if (t_out >= t_exit) {
            break;
        }
        t_in = t_out;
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
    return max((frame.world_dims + (step - 1u)) >> vec3<u32>(level + 1u), vec3<u32>(1u));
}

// The word of occupancy level `level` that holds `cell` of that level: for
// level zero a bit per id cell under it that is occupied and, eight bits up,
// a bit per one that is exact; for the others a bit per cell of the level
// below under it that holds anything, bit `x + 2 y + 4 z`.
fn world_level_word(level: u32, cell: vec3<i32>) -> u32 {
    let extent = world_level_extent(level);
    let c = vec3<u32>(cell);
    return world_cells[world_level_offset(level) + c.x + extent.x * (c.y + extent.y * c.z)];
}

// Where the words of occupancy level `level` start: the frame names the
// first four levels, and each level above follows the one below it.
fn world_level_offset(level: u32) -> u32 {
    if (level < 4u) {
        return frame.world_offsets[level];
    }
    var offset = frame.world_offsets[3];
    for (var below = 3u; below < level; below++) {
        let extent = world_level_extent(below);
        offset += extent.x * extent.y * extent.z;
    }
    return offset;
}

// Whether the word of an occupancy level above the first says that the cell
// `under` of the level below, one of the eight under the word's own cell,
// holds anything.
fn world_child_bit(word: u32, under: vec3<i32>) -> bool {
    let corner = under & vec3<i32>(1);
    return ((word >> u32(corner.x + 2 * corner.y + 4 * corner.z)) & 1u) != 0u;
}

// The hit of a ray that entered `cell` of the world volume, an exact cell of
// grid `g`, by the world face `face` at `t`: the voxel of the grid at the
// cell's centre, and the face in the grid's own axes.
fn exact_cell_hit(g: u32, cell: vec3<i32>, face: u32, t: f32) -> Hit {
    let rec = grids[g];
    let centre = frame.world_origin + (vec3<f32>(cell) + 0.5) * frame.voxel_size;
    let voxel = vec3<i32>(floor(world_to_grid(rec, centre - rec.origin) / frame.voxel_size));
    let normal = world_to_grid(rec, face_normal(face));
    let size = abs(normal);
    var axis = 2u;
    if (size.x > size.y && size.x > size.z) {
        axis = 0u;
    } else if (size.y > size.z) {
        axis = 1u;
    }
    let grid_face = axis * 2u + select(1u, 0u, normal[axis] > 0.0);
    return Hit(t, g, material_at(rec, voxel), grid_face);
}

// Walks the world volume along a ray and traces the grid of each occupied
// cell, stopping at the first hit. The walk remembers the blocks of sixteen
// and of eight cells it found occupied, with their words, and the level zero
// word it read last, so stepping from cell to cell inside them reads
// nothing, and it leaves empty space in blocks of two to sixty-four cells:
// an empty block of eight or of four beside one it remembers is told by the
// word of the block over it, without a read. A cell flagged exact is one
// opaque voxel of its grid, so the ray stops at the cell itself instead of
// walking the grid: with `any_hit` the hit names the distance and no
// material, and otherwise the voxel's material and the face the ray entered
// the cell by as well. With `any_hit`, a cell of another grid than the one
// the ray starts on whose centre lies in an opaque voxel stops the ray the
// same way once it is WORLD_NEAR_CELLS from its origin: a turned or moving
// body shades and occludes by its cells there, to within half a voxel, and
// a ray through a heap of rubble walks none of its pieces. The grid the ray
// starts on is always walked, from `self_origin`.
fn world_trace_volume_hit(
    origin: vec3<f32>,
    self_origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    self_grid: u32,
    any_hit: bool,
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
    var face = 0u;
    var open_coarse = vec3<i32>(-1);
    var open_middle = vec3<i32>(-1);
    var word_cell = vec3<i32>(-1);
    var coarse_word = 0u;
    var middle_word = 0u;
    var word = 0u;
    let max_steps = frame.world_dims.x + frame.world_dims.y + frame.world_dims.z;
    for (var i = 0u; i < max_steps; i++) {
        trace_steps += 1u;
        if (t >= t_exit) {
            return false;
        }
        var block = 0;
        let coarse = cell >> vec3<u32>(4u);
        if (any(coarse != open_coarse)) {
            let found = world_level_word(3u, coarse);
            if (found == 0u) {
                block = 16;
                if (world_level_word(4u, cell >> vec3<u32>(5u)) == 0u) {
                    block = select(32, 64, world_level_word(5u, cell >> vec3<u32>(6u)) == 0u);
                }
            } else {
                open_coarse = coarse;
                coarse_word = found;
            }
        }
        let middle = cell >> vec3<u32>(3u);
        if (block == 0 && any(middle != open_middle)) {
            if (!world_child_bit(coarse_word, middle)) {
                block = 8;
            } else {
                open_middle = middle;
                middle_word = world_level_word(2u, middle);
            }
        }
        let fine = cell >> vec3<u32>(1u);
        if (block == 0 && any(fine != word_cell)) {
            let quad = cell >> vec3<u32>(2u);
            if (!world_child_bit(middle_word, quad)) {
                block = 4;
            } else if (!world_child_bit(world_level_word(1u, quad), fine)) {
                block = 2;
            } else {
                word = world_level_word(0u, fine);
                word_cell = fine;
            }
        }
        if (block == 0) {
            let child = cell & vec3<i32>(1);
            let bits = word >> u32(child.x + 2 * child.y + 4 * child.z);
            if ((bits & 1u) != 0u) {
                let exact = (bits & 0x100u) != 0u;
                if (exact && any_hit) {
                    *closest = Hit(t * frame.voxel_size, NO_GRID, 0u, face);
                    return true;
                }
                let c = vec3<u32>(cell);
                let id = world_cells[c.x + frame.world_dims.x * (c.y + frame.world_dims.y * c.z)];
                let g = (id & WORLD_CELL_ID_MASK) - 1u;
                if (exact) {
                    *closest = exact_cell_hit(g, cell, face, t * frame.voxel_size);
                    return true;
                }
                if (any_hit && (bits & 0x10000u) != 0u && g != self_grid && t > WORLD_NEAR_CELLS) {
                    *closest = Hit(t * frame.voxel_size, NO_GRID, 0u, face);
                    return true;
                }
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
            let lo = vec3<f32>(cell & vec3<i32>(~(block - 1)));
            let hi = lo + f32(block);
            let t_out = max((lo - o) * inv, (hi - o) * inv);
            let exit_axis = min_axis(t_out);
            let block_exit = t_out[exit_axis] + 1e-4;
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
                face = face_of(exit_axis, step_dir[exit_axis]);
                continue;
            }
        }
        let axis = min_axis(t_next);
        t = t_next[axis];
        cell[axis] += step_dir[axis];
        t_next[axis] += t_delta[axis];
        face = face_of(axis, step_dir[axis]);
        if (cell[axis] < 0 || cell[axis] >= i32(bounds[axis])) {
            return false;
        }
    }
    return false;
}

// Walks the cell indexes along a ray: the near index of small cells around
// the camera, when the frame has one, then the index that spans every grid.
// The header of the spanning index names where the near one starts.
fn indexes_trace(
    origin: vec3<f32>,
    self_origin: vec3<f32>,
    direction: vec3<f32>,
    self_grid: u32,
    any_hit: bool,
    bricks: bool,
    closest: ptr<function, Hit>,
) -> bool {
    var found = false;
    let near = aux_words[frame.fallback_base + FALLBACK_NEAR_WORD];
    if (near != 0u
        && index_trace(near, origin, self_origin, direction, (*closest).t, self_grid, any_hit, bricks, closest)) {
        if (any_hit) {
            return true;
        }
        found = true;
    }
    if (index_trace(frame.fallback_base, origin, self_origin, direction, (*closest).t, self_grid, any_hit, bricks, closest)) {
        found = true;
    }
    return found;
}

// Whether anything lies along the ray, and a hit along it in `found`, which
// need not be the nearest; `self_origin` replaces the origin for the grid the
// ray starts on, so it can leave its own surface. Grids inside the world volume
// are found through it and the others through the cell indexes.
fn world_trace_any_hit(
    origin: vec3<f32>,
    self_origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    self_grid: u32,
    found: ptr<function, Hit>,
) -> bool {
    *found = empty_hit(t_max, NO_GRID);
    if (frame.world_enabled == 0u) {
        return false;
    }
    if (world_trace_volume_hit(origin, self_origin, direction, t_max, self_grid, true, found)) {
        return true;
    }
    if (frame.fallback_grid_count != 0u) {
        *found = empty_hit(t_max, NO_GRID);
        return indexes_trace(origin, self_origin, direction, self_grid, true, false, found);
    }
    return false;
}

// Whether anything lies along the ray; `self_origin` replaces the origin for
// the grid the ray starts on, so it can leave its own surface.
fn world_trace_any(
    origin: vec3<f32>,
    self_origin: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
    self_grid: u32,
) -> bool {
    var unused: Hit;
    return world_trace_any_hit(origin, self_origin, direction, t_max, self_grid, &unused);
}

// The nearest hit along the ray in the volume and the cell indexes.
fn world_trace_closest(origin: vec3<f32>, direction: vec3<f32>, t_max: f32, closest: ptr<function, Hit>) -> bool {
    *closest = empty_hit(t_max, NO_GRID);
    if (frame.world_enabled == 0u) {
        return false;
    }
    var found = world_trace_volume_hit(origin, origin, direction, t_max, NO_GRID, false, closest);
    if (frame.fallback_grid_count != 0u
        && indexes_trace(origin, origin, direction, NO_GRID, false, false, closest)) {
        found = true;
    }
    return found;
}

// The nearest hit along the ray as `world_trace_closest` finds it, but with
// the grids of the cell indexes walked a brick at a time, as
// `trace_grid_bricks` does: for long rays that ask how open a place is.
fn world_trace_bricks(origin: vec3<f32>, direction: vec3<f32>, t_max: f32, closest: ptr<function, Hit>) -> bool {
    *closest = empty_hit(t_max, NO_GRID);
    if (frame.world_enabled == 0u) {
        return false;
    }
    var found = world_trace_volume_hit(origin, origin, direction, t_max, NO_GRID, false, closest);
    if (frame.fallback_grid_count != 0u
        && indexes_trace(origin, origin, direction, NO_GRID, false, true, closest)) {
        found = true;
    }
    return found;
}

// The distance to the nearest hit along the ray, or `t_max` when nothing is
// hit. It is the distance `world_trace_closest` finds, without the material
// and face of what was hit: an exact cell of the volume stops the ray without
// its grid being read.
fn world_trace_first(origin: vec3<f32>, direction: vec3<f32>, t_max: f32, t_hit: ptr<function, f32>) -> bool {
    var hit = empty_hit(t_max, NO_GRID);
    *t_hit = t_max;
    if (frame.world_enabled == 0u) {
        return false;
    }
    var found = world_trace_volume_hit(origin, origin, direction, t_max, NO_GRID, true, &hit);
    if (frame.fallback_grid_count != 0u
        && indexes_trace(origin, origin, direction, NO_GRID, false, false, &hit)) {
        found = true;
    }
    *t_hit = hit.t;
    return found;
}
