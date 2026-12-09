// Builds the world volume: the grid id of every cell and the occupancy
// levels over them. An id carries WORLD_CELL_OPAQUE where the voxel at the
// cell's centre lets no light through, and WORLD_CELL_EXACT where the cell is
// exactly one such voxel of its grid, so a ray may stop at the cell without
// walking the grid. Needs frame.wgsl.
//
// A dispatch works through a run of the pass list: the boxes it gathers or
// downsamples, BOX_WORDS words each, or the grids it splats, a word each.

// What one dispatch reads: the word of the pass list its run starts at, how
// many boxes or grids the run holds, the workgroups across a dispatch over
// boxes, and the level to downsample into or the workgroups that splat one
// grid.
struct VolumePass {
    first: u32,
    count: u32,
    width: u32,
    value: u32,
}

@group(0) @binding(8) var<storage, read_write> world_cells: array<atomic<u32>>;
@group(1) @binding(0) var<uniform> pass_params: VolumePass;
@group(1) @binding(1) var<storage, read> pass_list: array<u32>;

const BUILD_GROUP_SIZE: u32 = 256u;
const UNIFORM_LEVELS: u32 = 4u;

// The words of a box in the pass list: its first cell, a value, its size, a
// count, its workgroups along each axis and the workgroups of the boxes
// before it in its dispatch.
const BOX_WORDS: u32 = 12u;
const BOX_GROUPS_BEFORE: u32 = 11u;

// The cell a thread of a dispatch over boxes works on, with the value and
// the count of its box; not `valid` for a thread past the cells of its box.
struct BoxCell {
    valid: bool,
    cell: vec3<i32>,
    value: u32,
    count: u32,
}

// Finds the box of the run that workgroup `group_id` of a dispatch `width`
// workgroups across belongs to, by the workgroups before each box, and the
// cell of it that the thread `local` of the workgroup takes: a box is cut
// into workgroups of 4x4x4 cells, counted along X, then Y, then Z.
fn box_cell(group_id: vec3<u32>, local: vec3<u32>) -> BoxCell {
    var found = BoxCell(false, vec3<i32>(0), 0u, 0u);
    let group = group_id.x + group_id.y * pass_params.width;
    var low = 0u;
    var high = pass_params.count;
    for (var round = 0u; round < 32u && high - low > 1u; round++) {
        let middle = (low + high) / 2u;
        if (pass_list[pass_params.first + middle * BOX_WORDS + BOX_GROUPS_BEFORE] <= group) {
            low = middle;
        } else {
            high = middle;
        }
    }
    let at = pass_params.first + low * BOX_WORDS;
    let groups = vec3<u32>(pass_list[at + 8u], pass_list[at + 9u], pass_list[at + 10u]);
    let within = group - pass_list[at + BOX_GROUPS_BEFORE];
    if (pass_params.count == 0u || within >= groups.x * groups.y * groups.z) {
        return found;
    }
    let block = vec3<u32>(within % groups.x, (within / groups.x) % groups.y, within / (groups.x * groups.y));
    let thread = block * 4u + local;
    let size = vec3<u32>(pass_list[at + 4u], pass_list[at + 5u], pass_list[at + 6u]);
    if (any(thread >= size)) {
        return found;
    }
    let low_cell = vec3<i32>(
        bitcast<i32>(pass_list[at]),
        bitcast<i32>(pass_list[at + 1u]),
        bitcast<i32>(pass_list[at + 2u]),
    );
    found.valid = true;
    found.cell = low_cell + vec3<i32>(thread);
    found.value = pass_list[at + 3u];
    found.count = pass_list[at + 7u];
    return found;
}


fn level_extent(level: u32) -> vec3<u32> {
    let step = 2u << level;
    return max((frame.world_dims + (step - 1u)) / step, vec3<u32>(1u));
}

fn id_index(cell: vec3<i32>) -> u32 {
    let c = vec3<u32>(cell);
    return c.x + frame.world_dims.x * (c.y + frame.world_dims.y * c.z);
}

// Where the words of occupancy level `level` start: the frame names the
// first levels, and each level above follows the one below it.
fn level_offset(level: u32) -> u32 {
    if (level < UNIFORM_LEVELS) {
        return frame.world_offsets[level];
    }
    var offset = frame.world_offsets[UNIFORM_LEVELS - 1u];
    for (var below = UNIFORM_LEVELS - 1u; below < level; below++) {
        let extent = level_extent(below);
        offset += extent.x * extent.y * extent.z;
    }
    return offset;
}

fn occupancy_index(level: u32, cell: vec3<i32>) -> u32 {
    let extent = level_extent(level);
    let c = vec3<u32>(cell);
    return level_offset(level) + c.x + extent.x * (c.y + extent.y * c.z);
}

fn grid_material(rec: GridRecord, index: u32) -> u32 {
    let word = voxels[rec.voxel_word_offset + (index >> 2u)];
    return (word >> ((index & 3u) * 8u)) & 0xFFu;
}

fn grid_voxel(rec: GridRecord, voxel: vec3<i32>) -> u32 {
    let index = u32(voxel.x) + rec.dims.x * (u32(voxel.y) + rec.dims.y * u32(voxel.z));
    return grid_material(rec, index);
}

// Whether `axis` is a unit vector along one of the world's axes, either way.
fn along_axis(axis: vec3<f32>) -> bool {
    let size = abs(axis);
    let longest = max(size.x, max(size.y, size.z));
    return abs(longest - 1.0) < 1e-5 && size.x + size.y + size.z - longest < 1e-5;
}

// Whether the voxels of a grid coincide with cells of the volume: its basis
// columns lie along the world's axes at unit length, turned by quarter turns
// at most, and its origin lies a whole number of cells from the volume's.
fn grid_exact(rec: GridRecord) -> bool {
    let offset = (rec.origin - frame.world_origin) / frame.voxel_size;
    return along_axis(rec.basis_x) && along_axis(rec.basis_y) && along_axis(rec.basis_z)
        && all(abs(offset - round(offset)) < vec3<f32>(1e-3));
}

// What a cell holds for a voxel of `material` in grid `g`: the id, flagged
// opaque when the voxel lets no light through, and exact when `exact` holds
// for the grid as well.
fn cell_value(g: u32, rec: GridRecord, material: u32, exact: bool) -> u32 {
    let opaque = palette_surface(rec.palette_offset, material).b <= 0.0;
    return (g + 1u) | select(0u, WORLD_CELL_EXACT, exact && opaque) | select(0u, WORLD_CELL_OPAQUE, opaque);
}

// Writes the id of grid `g` into every cell one of its voxels covers. Each
// grid is splatted by `slices` workgroups, so that a large grid is written by
// thousands of threads and a fragment of a few voxels by the 256 of one
// group; `first` is the first voxel of this thread, and it takes every voxel
// a stride on.
fn splat_grid(g: u32, first: u32, slices: u32) {
    let rec = grids[g];
    if (!grid_casts(rec.dissolve)) {
        return;
    }
    let total = rec.dims.x * rec.dims.y * rec.dims.z;
    let bounds = vec3<i32>(frame.world_dims);
    let half_voxel = 0.5 * frame.voxel_size;
    let extent = half_voxel * (abs(rec.basis_x) + abs(rec.basis_y) + abs(rec.basis_z));
    let exact = grid_exact(rec);
    let stride = BUILD_GROUP_SIZE * max(slices, 1u);
    for (var index = first; index < total; index += stride) {
        let material = grid_material(rec, index);
        if (material == 0u) {
            continue;
        }
        let value = cell_value(g, rec, material, exact);
        let x = index % rec.dims.x;
        let y = (index / rec.dims.x) % rec.dims.y;
        let z = index / (rec.dims.x * rec.dims.y);
        let local_position = (vec3<f32>(f32(x), f32(y), f32(z)) + 0.5) * frame.voxel_size;
        let world = rec.origin + grid_to_world(rec, local_position);
        let base = (world - frame.world_origin) / frame.voxel_size;
        let span = extent / frame.voxel_size;
        let lo = max(vec3<i32>(floor(base - span - 0.5)), vec3<i32>(0));
        let hi = min(vec3<i32>(ceil(base + span - 0.5)), bounds - 1);
        for (var cz = lo.z; cz <= hi.z; cz++) {
            for (var cy = lo.y; cy <= hi.y; cy++) {
                for (var cx = lo.x; cx <= hi.x; cx++) {
                    let c = vec3<i32>(cx, cy, cz);
                    let centre = frame.world_origin + (vec3<f32>(c) + 0.5) * frame.voxel_size;
                    let offset = world_to_grid(rec, centre - rec.origin) - local_position;
                    if (all(abs(offset) <= vec3<f32>(half_voxel))) {
                        atomicMax(&world_cells[id_index(c)], value);
                    }
                }
            }
        }
    }
}

// Splats the grids of the run: on a rebuild every grid, and otherwise the
// candidate grids of the regions that were cleared. A grid also writes its
// cells outside those regions, which already hold its id or a higher one, so
// nothing there changes.
@compute @workgroup_size(256, 1, 1)
fn splat(@builtin(workgroup_id) group_id: vec3<u32>, @builtin(local_invocation_index) local: u32) {
    if (group_id.x >= pass_params.count) {
        return;
    }
    splat_grid(pass_list[pass_params.first + group_id.x], local + BUILD_GROUP_SIZE * group_id.y, pass_params.value);
}

// Gives every cell of the boxes of the run the highest id among the
// candidate grids of its box that hold a voxel there, or none: a box of no
// candidates is cleared.
@compute @workgroup_size(4, 4, 4)
fn gather(@builtin(workgroup_id) group_id: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>) {
    let work = box_cell(group_id, local);
    if (!work.valid) {
        return;
    }
    let cell = work.cell;
    let centre = frame.world_origin + (vec3<f32>(cell) + 0.5) * frame.voxel_size;
    var owner = 0u;
    for (var i = 0u; i < work.count; i++) {
        let g = pass_list[work.value + i];
        let rec = grids[g];
        let voxel = vec3<i32>(floor(world_to_grid(rec, centre - rec.origin) / frame.voxel_size));
        if (!grid_casts(rec.dissolve) || any(voxel < vec3<i32>(0)) || any(voxel >= vec3<i32>(rec.dims))) {
            continue;
        }
        let material = grid_voxel(rec, voxel);
        if (material != 0u) {
            owner = max(owner, cell_value(g, rec, material, grid_exact(rec)));
        }
    }
    atomicStore(&world_cells[id_index(cell)], owner);
}

fn source_value(level: u32, source: vec3<i32>) -> u32 {
    if (level == 0u) {
        if (any(source >= vec3<i32>(frame.world_dims))) {
            return 0u;
        }
        return atomicLoad(&world_cells[id_index(source)]);
    }
    if (any(source >= vec3<i32>(level_extent(level - 1u)))) {
        return 0u;
    }
    return atomicLoad(&world_cells[occupancy_index(level - 1u, source)]);
}

// Reduces 2x2x2 cells of a level into one of the next, over the boxes of the
// run. A cell of level zero holds a bit per id cell under it that is
// occupied, bit `x + 2 y + 4 z`, eight bits up the same for the ones flagged
// WORLD_CELL_EXACT and sixteen up for the ones flagged WORLD_CELL_OPAQUE, so
// a ray reads the ids only where it needs the grid; a cell of the other
// levels holds a bit per cell under it that holds anything, so a ray reads a
// cell only when something lies under it.
@compute @workgroup_size(4, 4, 4)
fn downsample(@builtin(workgroup_id) group_id: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>) {
    let level = pass_params.value;
    let work = box_cell(group_id, local);
    let target_cell = work.cell;
    if (!work.valid || any(target_cell >= vec3<i32>(level_extent(level)))) {
        return;
    }
    var mask = 0u;
    for (var z = 0; z < 2; z++) {
        for (var y = 0; y < 2; y++) {
            for (var x = 0; x < 2; x++) {
                let value = source_value(level, target_cell * 2 + vec3<i32>(x, y, z));
                let bit = u32(x + 2 * y + 4 * z);
                mask |= select(0u, 1u << bit, value != 0u);
                mask |= select(0u, 0x100u << bit, (value & WORLD_CELL_EXACT) != 0u);
                mask |= select(0u, 0x10000u << bit, (value & WORLD_CELL_OPAQUE) != 0u);
            }
        }
    }
    if (level == 0u) {
        atomicStore(&world_cells[occupancy_index(level, target_cell)], mask);
        return;
    }
    atomicStore(&world_cells[occupancy_index(level, target_cell)], mask & 0xFFu);
}
