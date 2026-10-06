// Depth of field, first step: the colour with its signed blur radius in
// pixels, negative in front of the focus. Needs frame.wgsl and post.wgsl.

@group(1) @binding(0) var color_source: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(2) var<storage, read> focus: array<f32>;
@group(1) @binding(3) var dof_input: texture_storage_2d<rgba16float, write>;

// The inverse distance in focus: measured or manual.
fn focus_inverse() -> f32 {
    if (post.auto_focus != 0u && focus[1] > 0.0) {
        return focus[0];
    }
    return post.focus_inverse;
}

// Writes the colour and blur radius of a pixel.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    let distance = textureLoad(gbuffer_position, px, 0).w;
    let inverse = select(0.0, 1.0 / distance, distance > 0.0);
    let radius = clamp((focus_inverse() - inverse) * post.blur_scale, -post.max_radius, post.max_radius);
    textureStore(dof_input, px, vec4<f32>(textureLoad(color_source, px, 0).rgb, radius));
}
