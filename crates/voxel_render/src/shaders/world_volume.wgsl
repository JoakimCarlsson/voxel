// Builds the world volume: the grid id of every cell and four occupancy
// levels over them. Needs frame.wgsl.

struct VolumePass {
    min: vec3<i32>,
    value: u32,
    size: vec3<u32>,
    count: u32,
}

@group(0) @binding(8) var<storage, read_write> world_cells: array<atomic<u32>>;
@group(1) @binding(0) var<uniform> pass_params: VolumePass;
@group(1) @binding(1) var<storage, read> candidates: array<u32>;

const BUILD_GROUP_SIZE: u32 = 256u;
const SPLAT_SLICES: u32 = 64u;
const OCCUPANCY_LEVELS: u32 = 4u;

fn level_extent(level: u32) -> vec3<u32> {
    let step = 2u << level;
    return max((frame.world_dims + (step - 1u)) / step, vec3<u32>(1u));
}

fn id_index(cell: vec3<i32>) -> u32 {
    let c = vec3<u32>(cell);
    return c.x + frame.world_dims.x * (c.y + frame.world_dims.y * c.z);
}

fn occupancy_index(level: u32, cell: vec3<i32>) -> u32 {
    let extent = level_extent(level);
    let c = vec3<u32>(cell);
    return frame.world_offsets[level] + c.x + extent.x * (c.y + extent.y * c.z);
}

fn grid_material(rec: GridRecord, index: u32) -> u32 {
    let word = voxels[rec.voxel_word_offset + (index >> 2u)];
    return (word >> ((index & 3u) * 8u)) & 0xFFu;
}

fn grid_voxel(rec: GridRecord, voxel: vec3<i32>) -> u32 {
    let index = u32(voxel.x) + rec.dims.x * (u32(voxel.y) + rec.dims.y * u32(voxel.z));
    return grid_material(rec, index);
}

// Writes the id of grid `g` into every cell one of its voxels covers. Each
// grid is splatted by SPLAT_SLICES workgroups, so that a large grid is
// written by thousands of threads and not by the 256 of one group; `first` is
// the first voxel of this thread, and it takes every voxel a stride on.
fn splat_grid(g: u32, first: u32) {
    let rec = grids[g];
    if (!grid_casts(rec.dissolve)) {
        return;
    }
    let total = rec.dims.x * rec.dims.y * rec.dims.z;
    let bounds = vec3<i32>(frame.world_dims);
    let half_voxel = 0.5 * frame.voxel_size;
    let extent = half_voxel * (abs(rec.basis_x) + abs(rec.basis_y) + abs(rec.basis_z));
    for (var index = first; index < total; index += BUILD_GROUP_SIZE * SPLAT_SLICES) {
        if (grid_material(rec, index) == 0u) {
            continue;
        }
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
                        atomicMax(&world_cells[id_index(c)], g + 1u);
                    }
                }
            }
        }
    }
}

@compute @workgroup_size(256, 1, 1)
fn build(@builtin(workgroup_id) group_id: vec3<u32>, @builtin(local_invocation_index) local: u32) {
    if (group_id.x >= frame.grid_count) {
        return;
    }
    splat_grid(group_id.x, local + BUILD_GROUP_SIZE * group_id.y);
}

// Splats the candidate grids of a region that was cleared. A grid also
// writes its cells outside the region, which already hold its id or a higher
// one, so nothing there changes.
@compute @workgroup_size(256, 1, 1)
fn splat(@builtin(workgroup_id) group_id: vec3<u32>, @builtin(local_invocation_index) local: u32) {
    if (group_id.x >= pass_params.count) {
        return;
    }
    splat_grid(candidates[pass_params.value + group_id.x], local + BUILD_GROUP_SIZE * group_id.y);
}

@compute @workgroup_size(4, 4, 4)
fn gather(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    if (any(thread_id >= pass_params.size)) {
        return;
    }
    let cell = pass_params.min + vec3<i32>(thread_id);
    let centre = frame.world_origin + (vec3<f32>(cell) + 0.5) * frame.voxel_size;
    var owner = 0u;
    for (var i = 0u; i < pass_params.count; i++) {
        let g = candidates[pass_params.value + i];
        let rec = grids[g];
        let voxel = vec3<i32>(floor(world_to_grid(rec, centre - rec.origin) / frame.voxel_size));
        if (!grid_casts(rec.dissolve) || any(voxel < vec3<i32>(0)) || any(voxel >= vec3<i32>(rec.dims))) {
            continue;
        }
        if (grid_voxel(rec, voxel) != 0u) {
            owner = max(owner, g + 1u);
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

@compute @workgroup_size(4, 4, 4)
fn downsample(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let level = pass_params.value;
    let target_cell = pass_params.min + vec3<i32>(thread_id);
    if (any(thread_id >= pass_params.size) || any(target_cell >= vec3<i32>(level_extent(level)))) {
        return;
    }
    var any_set = 0u;
    for (var z = 0; z < 2; z++) {
        for (var y = 0; y < 2; y++) {
            for (var x = 0; x < 2; x++) {
                any_set |= source_value(level, target_cell * 2 + vec3<i32>(x, y, z));
            }
        }
    }
    atomicStore(&world_cells[occupancy_index(level, target_cell)], select(0u, 1u, any_set != 0u));
}
