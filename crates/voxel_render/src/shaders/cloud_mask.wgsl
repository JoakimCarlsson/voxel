// Marks the tiles of the cloud image that show sky. A tile is the eight by
// eight cells one workgroup of the cloud march covers, and it is marked when
// nothing was hit at one of the pixels under it. The march leaves out the
// cells with no marked tile around them, which is most of the image indoors.
// Needs frame.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var cloud_mask: texture_storage_2d<r32uint, write>;

var<workgroup> tile_sky: atomic<u32>;

// Whether a pixel under the cloud cell `cell` shows sky.
fn cell_shows_sky(cell: vec2<u32>) -> bool {
    for (var y = 0u; y < CLOUD_SCALE; y++) {
        for (var x = 0u; x < CLOUD_SCALE; x++) {
            let px = cell * CLOUD_SCALE + vec2<u32>(x, y);
            if (all(px < frame.extent) && textureLoad(gbuffer_position, vec2<i32>(px), 0).w <= 0.0) {
                return true;
            }
        }
    }
    return false;
}

// Looks at one cell a thread and writes whether any of the workgroup's showed sky.
@compute @workgroup_size(8, 8, 1)
fn main(
    @builtin(global_invocation_id) thread_id: vec3<u32>,
    @builtin(workgroup_id) tile: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    if (local == 0u) {
        atomicStore(&tile_sky, 0u);
    }
    workgroupBarrier();
    if (cell_shows_sky(thread_id.xy)) {
        atomicStore(&tile_sky, 1u);
    }
    workgroupBarrier();
    if (local == 0u) {
        textureStore(cloud_mask, vec2<i32>(tile.xy), vec4<u32>(atomicLoad(&tile_sky), 0u, 0u, 0u));
    }
}
