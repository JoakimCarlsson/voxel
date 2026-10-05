// Fills the cover map by tracing straight down from above each ground texel.
// Needs frame.wgsl and trace.wgsl.

@group(1) @binding(0) var cover_out: texture_storage_2d<r32float, write>;

// Stores the height of the first solid voxel below each texel.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let texel = thread_id.xy;
    if (any(texel >= vec2<u32>(COVER_MAP_SIZE))) {
        return;
    }
    let size = frame.cover_extent / f32(COVER_MAP_SIZE);
    let ground = frame.cover_origin + (vec2<f32>(texel) + 0.5) * size;
    let top = frame.cover_base + frame.cover_range;
    var t_hit: f32;
    if (world_trace_first(vec3<f32>(ground.x, top, ground.y), vec3<f32>(0.0, -1.0, 0.0), frame.cover_range, &t_hit)) {
        textureStore(cover_out, vec2<i32>(texel), vec4<f32>(top - t_hit));
    } else {
        textureStore(cover_out, vec2<i32>(texel), vec4<f32>(NO_COVER_HEIGHT));
    }
}
