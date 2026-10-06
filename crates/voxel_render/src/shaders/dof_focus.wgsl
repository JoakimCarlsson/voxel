// Auto focus: the harmonic mean distance of a disc in the middle of the view,
// eased into the stored inverse focus distance. Needs frame.wgsl and post.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var<storage, read_write> focus: array<f32>;

const FOCUS_SIDE: u32 = 8u;
const FOCUS_THREADS: u32 = 64u;
const FOCUS_SAMPLES: u32 = 256u;
const FOCUS_RADIUS: f32 = 0.04;

var<workgroup> focus_sums: array<f32, 64>;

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

// Writes the eased inverse focus distance and a written flag.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(local_invocation_id) thread_id: vec3<u32>) {
    let lane = thread_id.y * FOCUS_SIDE + thread_id.x;
    var sum = 0.0;
    for (var index = lane; index < FOCUS_SAMPLES; index += FOCUS_THREADS) {
        sum += inverse_distance(index);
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
        let measured = focus_sums[0] / f32(FOCUS_SAMPLES);
        let blend = select(1.0, post.focus_blend, focus[1] > 0.0);
        focus[0] = mix(focus[0], measured, blend);
        focus[1] = 1.0;
    }
}
