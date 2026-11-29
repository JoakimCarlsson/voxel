// Resolves the checkerboard of glass and what lies behind it into one colour
// per pixel from each sample and its four neighbours. Needs frame.wgsl.

@group(1) @binding(0) var color_current: texture_2d<f32>;
@group(1) @binding(1) var glass_tint: texture_2d<f32>;
@group(1) @binding(2) var glass_front: texture_2d<f32>;
@group(1) @binding(3) var color_resolved: texture_storage_2d<rgba16float, write>;
@group(1) @binding(4) var gbuffer_position: texture_2d<f32>;

const GLASS_DEPTH_MARGIN: f32 = 0.1;

const CROSS: array<vec2<i32>, 4> = array<vec2<i32>, 4>(
    vec2<i32>(-1, 0), vec2<i32>(1, 0), vec2<i32>(0, -1), vec2<i32>(0, 1),
);

// The pixel `px` clamped to the image.
fn clamped(px: vec2<i32>) -> vec2<i32> {
    return clamp(px, vec2<i32>(0), vec2<i32>(frame.extent) - 1);
}

// Whether a sample at view distance `far` lies behind glass at `near`, the sky lying behind everything.
fn behind(far: f32, near: f32) -> bool {
    return far <= 0.0 || far > near + GLASS_DEPTH_MARGIN * frame.voxel_size;
}

// The current colour of `px` with the checkerboard glass resolved: a glass
// sample adds its transmittance times the light of the neighbouring samples
// behind it, less what lies in front of the glass; a sample that lies behind
// glass is seen through the mean of the glass neighbours in front of it, and
// a sample beside glass but not behind it, as the frame of a window, keeps
// its own colour.
fn resolved_current(px: vec2<i32>) -> vec3<f32> {
    let color = textureLoad(color_current, px, 0).rgb;
    let tint = textureLoad(glass_tint, px, 0);
    let distance = textureLoad(gbuffer_position, px, 0).w;
    let glass = tint.a > 0.0;
    var other_color = vec3<f32>(0.0);
    var other_tint = vec3<f32>(0.0);
    var other_front = vec3<f32>(0.0);
    var others = 0.0;
    var fallback = vec3<f32>(0.0);
    var fallbacks = 0.0;
    for (var index = 0; index < 4; index++) {
        let neighbour = clamped(px + CROSS[index]);
        let neighbour_tint = textureLoad(glass_tint, neighbour, 0);
        if ((neighbour_tint.a > 0.0) == glass) {
            continue;
        }
        let neighbour_color = textureLoad(color_current, neighbour, 0).rgb;
        let neighbour_distance = textureLoad(gbuffer_position, neighbour, 0).w;
        fallback += neighbour_color;
        fallbacks += 1.0;
        let in_order = select(behind(distance, neighbour_distance), behind(neighbour_distance, distance), glass);
        if (!in_order) {
            continue;
        }
        other_color += neighbour_color;
        other_tint += neighbour_tint.rgb;
        other_front += textureLoad(glass_front, neighbour, 0).rgb;
        others += 1.0;
    }
    if (glass) {
        let front = textureLoad(glass_front, px, 0).rgb;
        let seen = select(fallback / max(fallbacks, 1.0), other_color / max(others, 1.0), others > 0.0);
        if (others == 0.0 && fallbacks == 0.0) {
            return color;
        }
        return color + tint.rgb * max(seen - front, vec3<f32>(0.0));
    }
    if (others == 0.0) {
        return color;
    }
    return other_color / others + other_tint / others * max(color - other_front / others, vec3<f32>(0.0));
}

// Writes the resolved colour of a pixel.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    let reactive = textureLoad(color_current, px, 0).a;
    textureStore(color_resolved, px, vec4<f32>(resolved_current(px), reactive));
}
