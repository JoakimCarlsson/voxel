// Motion blur: averages the colour along each pixel's screen motion over the
// open shutter, found by reprojecting its surface through the previous pose of
// its grid. Needs frame.wgsl and post.wgsl.

@group(1) @binding(0) var color_source: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(2) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(3) var post_color: texture_storage_2d<rgba16float, write>;

const MOTION_TAPS: f32 = 8.0;
const SKY_DISTANCE: f32 = 1000.0;

// The pixels the pixel `px` moved since the previous frame, zero where it cannot be reprojected.
fn screen_motion(px: vec2<i32>) -> vec2<f32> {
    let position = textureLoad(gbuffer_position, px, 0);
    var previous: vec3<f32>;
    if (position.w > 0.0) {
        previous = previous_position(position.xyz, textureLoad(gbuffer_surface, px, 0).x);
    } else {
        previous = frame.prev_camera_position + pixel_ray(px).direction * SKY_DISTANCE;
    }
    let clip = frame.prev_view_projection * vec4<f32>(previous, 1.0);
    if (clip.w <= 0.0) {
        return vec2<f32>(0.0);
    }
    let ndc = clip.xy / clip.w;
    let pixel = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * vec2<f32>(frame.extent);
    return vec2<f32>(px) + 0.5 - pixel;
}

// The colour nearest the pixel position `position`.
fn color_at(position: vec2<f32>) -> vec3<f32> {
    let last = vec2<i32>(frame.extent) - 1;
    return textureLoad(color_source, clamp(vec2<i32>(floor(position)), vec2<i32>(0), last), 0).rgb;
}

// Writes the blurred colour of a pixel.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    let own = textureLoad(color_source, px, 0).rgb;
    if (frame.frame_index == 0u) {
        textureStore(post_color, px, vec4<f32>(own, 1.0));
        return;
    }
    var motion = screen_motion(px) * post.shutter;
    let length_pixels = length(motion);
    if (length_pixels > post.max_motion) {
        motion *= post.max_motion / length_pixels;
    }
    let taps = min(floor(min(length_pixels, post.max_motion) * 0.5), MOTION_TAPS);
    if (taps < 1.0) {
        textureStore(post_color, px, vec4<f32>(own, 1.0));
        return;
    }
    let center = vec2<f32>(px) + 0.5;
    var color = own;
    var total = 1.0;
    for (var index = 1.0; index <= taps; index += 1.0) {
        let t = 0.5 * index / taps;
        let weight = 1.0 - 2.0 * t + 0.5 / taps;
        color += (color_at(center + motion * t) + color_at(center - motion * t)) * weight;
        total += 2.0 * weight;
    }
    textureStore(post_color, px, vec4<f32>(color / total, 1.0));
}
