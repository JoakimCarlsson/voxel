// Auto focus: the harmonic mean distances of a small and a large disc in the
// middle of the view, eased into the stored range of distances in focus,
// which runs from the nearer of the two to the farther. What the camera looks
// at is sharp, and so is all that lies between it and what surrounds it.
// Needs frame.wgsl and post.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var<storage, read_write> focus: array<f32>;

const FOCUS_SIDE: u32 = 8u;
const FOCUS_THREADS: u32 = 64u;

// The samples of the large disc, of which the first FOCUS_INNER_SAMPLES fill
// the small one, and the radii of the two as shares of the image height.
const FOCUS_SAMPLES: u32 = 288u;
const FOCUS_INNER_SAMPLES: u32 = 32u;
const FOCUS_RADIUS: f32 = 0.15;

var<workgroup> focus_sums: array<vec2<f32>, 64>;

// The inverse view distance at the golden angle disc sample `index`, zero for the sky.
fn inverse_distance(index: u32) -> f32 {
    let extent = vec2<f32>(frame.extent);
    let radius = FOCUS_RADIUS * extent.y * sqrt((f32(index) + 0.5) / f32(FOCUS_SAMPLES));
    let angle = f32(index) * GOLDEN_ANGLE;
    let pixel = extent * 0.5 + vec2<f32>(cos(angle), sin(angle)) * radius;
    let last = vec2<i32>(frame.extent) - 1;
    let distance = textureLoad(gbuffer_position, clamp(vec2<i32>(pixel), vec2<i32>(0), last), 0).w;
    return select(0.0, 1.0 / distance, distance > 0.0);
}

// The farthest distance the focus eases over, which stands for the sky.
const FOCUS_FAR: f32 = 1000.0;

// The inverse distance `stored` eased toward `measured` by `blend`. The
// easing is of the distances and not of their inverses, so that the focus
// leaves a thing the camera brushed past as fast as it came to it.
fn eased_inverse(stored: f32, measured: f32, blend: f32) -> f32 {
    let stored_distance = 1.0 / max(stored, 1.0 / FOCUS_FAR);
    let measured_distance = 1.0 / max(measured, 1.0 / FOCUS_FAR);
    return 1.0 / mix(stored_distance, measured_distance, blend);
}

// Writes the eased inverse distances of the near and the far end of the
// focus, in the first and third number, and a written flag between them.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(local_invocation_id) thread_id: vec3<u32>) {
    let lane = thread_id.y * FOCUS_SIDE + thread_id.x;
    var sum = vec2<f32>(0.0);
    for (var index = lane; index < FOCUS_SAMPLES; index += FOCUS_THREADS) {
        let inverse = inverse_distance(index);
        sum += vec2<f32>(select(0.0, inverse, index < FOCUS_INNER_SAMPLES), inverse);
    }
    focus_sums[lane] = sum;
    workgroupBarrier();
    for (var stride = FOCUS_THREADS / 2u; stride > 0u; stride = stride >> 1u) {
        if (lane < stride) {
            focus_sums[lane] += focus_sums[lane + stride];
        }
        workgroupBarrier();
    }
    if (lane == 0u) {
        let measured = focus_sums[0] / vec2<f32>(f32(FOCUS_INNER_SAMPLES), f32(FOCUS_SAMPLES));
        let blend = select(1.0, post.focus_blend, focus[1] > 0.0);
        focus[0] = eased_inverse(focus[0], max(measured.x, measured.y), blend);
        focus[2] = eased_inverse(focus[2], min(measured.x, measured.y), blend);
        focus[1] = 1.0;
    }
}
