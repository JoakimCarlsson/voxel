// Log-average luminance of the HDR colour over a 64 by 64 sample grid.
// Needs frame.wgsl.

@group(1) @binding(0) var color_resolved: texture_2d<f32>;
@group(1) @binding(1) var<storage, read_write> exposure_meter: array<f32>;

const METER_SIDE: u32 = 8u;
const METER_THREADS: u32 = 64u;
const METER_GRID: u32 = 64u;
const METER_MIN_LUMINANCE: f32 = 1e-4;
const METER_MAX_LUMINANCE: f32 = 1e4;

var<workgroup> meter_sums: array<f32, 64>;

// Writes the average log luminance and a written flag to the meter.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(local_invocation_id) thread_id: vec3<u32>) {
    let lane = thread_id.y * METER_SIDE + thread_id.x;
    let extent = vec2<f32>(frame.extent);
    var sum = 0.0;
    for (var row = 0u; row < METER_SIDE; row++) {
        for (var column = 0u; column < METER_SIDE; column++) {
            let cell = vec2<u32>(thread_id.x + column * METER_SIDE, thread_id.y + row * METER_SIDE);
            let pixel = vec2<i32>((vec2<f32>(cell) + 0.5) / f32(METER_GRID) * extent);
            let color = max(textureLoad(color_resolved, pixel, 0).rgb, vec3<f32>(0.0));
            sum += log(clamp(luminance(color), METER_MIN_LUMINANCE, METER_MAX_LUMINANCE));
        }
    }
    meter_sums[lane] = sum;
    workgroupBarrier();
    for (var stride = METER_THREADS / 2u; stride > 0u; stride = stride >> 1u) {
        if (lane < stride) {
            meter_sums[lane] += meter_sums[lane + stride];
        }
        workgroupBarrier();
    }
    if (lane == 0u) {
        exposure_meter[0] = meter_sums[0] / f32(METER_GRID * METER_GRID);
        exposure_meter[1] = 1.0;
    }
}
