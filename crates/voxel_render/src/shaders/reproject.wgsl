// Where a pixel's surface was in the previous frame, with the depth the
// history there should hold, shared by the disocclusion and temporal passes.
// Needs frame.wgsl and the including pass's `gbuffer_position` and
// `gbuffer_surface`.

const SKY_SURFACE: u32 = 0xffffffffu;
const SKY_REPROJECTION_DISTANCE: f32 = 1000.0;

struct Reprojection {
    pixel: vec2<f32>,
    inside: bool,
    sky: bool,
    expected_distance: f32,
    tolerance: f32,
}

// The pixel `px` clamped to the image.
fn clamped(px: vec2<i32>) -> vec2<i32> {
    return clamp(px, vec2<i32>(0), vec2<i32>(frame.extent) - 1);
}

// The pixel offset at which the frame of `jitter` drew what belongs at a pixel's centre.
fn jitter_pixels(jitter: vec2<f32>) -> vec2<f32> {
    return jitter * vec2<f32>(frame.extent) * 0.5;
}

// The surface id of the pixel `px`, or the sky surface where nothing was hit.
fn surface_of(px: vec2<i32>) -> u32 {
    if (textureLoad(gbuffer_position, px, 0).w > 0.0) {
        return textureLoad(gbuffer_surface, px, 0).x;
    }
    return SKY_SURFACE;
}

// The unjittered previous pixel position of the unjittered pixel `px`: what
// the jittered sample of `px` hit, carried through its grid's previous pose
// or, for the sky, by view direction, with both frames' jitter taken out so a
// still pixel maps onto itself; the view distance
// the history should hold there and its relative tolerance, 5% facing the
// camera widening to 10% edge-on.
fn reproject(px: vec2<i32>) -> Reprojection {
    let position = textureLoad(gbuffer_position, px, 0);
    let surface = surface_of(px);
    var result: Reprojection;
    result.sky = surface == SKY_SURFACE;
    result.expected_distance = 0.0;
    result.tolerance = 0.05;
    var previous: vec3<f32>;
    if (result.sky) {
        previous = frame.prev_camera_position + pixel_ray(px).direction * SKY_REPROJECTION_DISTANCE;
    } else {
        previous = previous_position(position.xyz, surface);
        result.expected_distance = length(previous - frame.prev_camera_position);
        result.tolerance = mix(0.05, 0.1, abs(1.0 + dot(pixel_ray(px).direction, surface_normal(surface))));
    }
    let clip = frame.prev_view_projection * vec4<f32>(previous, 1.0);
    let ndc = clip.xy / max(clip.w, 1e-6);
    result.pixel = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * vec2<f32>(frame.extent) - 0.5
        - jitter_pixels(frame.prev_jitter) + jitter_pixels(frame.jitter);
    result.inside = clip.w > 0.0 && all(result.pixel >= vec2<f32>(-0.5))
        && all(result.pixel <= vec2<f32>(frame.extent) - 0.5);
    return result;
}
