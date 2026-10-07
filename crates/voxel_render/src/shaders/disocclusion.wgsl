// The disocclusion mask: a pixel is new where its surface reprojects off
// screen, where the history there saw sky against a surface or the reverse, or
// where the view distance the history holds there differs from the reprojected
// one by more than the tolerance. Needs frame.wgsl and reproject.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2) var color_meta_in: texture_2d<u32>;
@group(1) @binding(3) var disocclusion: texture_storage_2d<r32uint, write>;

// Whether the history holds nothing of what `px` sees.
fn new_pixel(px: vec2<i32>) -> bool {
    if (frame.frame_index == 0u) {
        return true;
    }
    let reprojection = reproject(px);
    if (!reprojection.inside) {
        return true;
    }
    let stored = textureLoad(color_meta_in, clamped(vec2<i32>(round(reprojection.pixel))), 0);
    if (stored.x == 0u || (stored.y == SKY_SURFACE) != reprojection.sky) {
        return true;
    }
    if (reprojection.sky) {
        return false;
    }
    let difference = abs(bitcast<f32>(stored.x) - reprojection.expected_distance);
    return difference > reprojection.tolerance * reprojection.expected_distance;
}

// Writes one when the pixel is new.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    textureStore(disocclusion, px, vec4<u32>(u32(new_pixel(px)), 0u, 0u, 0u));
}
