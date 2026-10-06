// The block the depth of field and motion blur passes read. Layout matches
// `PostParams` in Rust.

struct PostParams {
    focus_inverse: f32,
    auto_focus: u32,
    blur_scale: f32,
    max_radius: f32,
    focus_blend: f32,
    shutter: f32,
    max_motion: f32,
    padding: u32,
}

@group(2) @binding(0) var<uniform> post: PostParams;

const GOLDEN_ANGLE: f32 = 2.39996323;
