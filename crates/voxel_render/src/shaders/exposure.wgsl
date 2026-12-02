// The brightness of the HDR colour the exposure follows: the mean of five
// patches of the image, the one in the middle counting for 0.4 and those in
// the middles of the four quarters for 0.15 each, so what the camera looks at
// decides and a bright rim does not. The mean is of the brightness itself and
// not of its logarithm: a night lit by a few lamps meters as its lamps, and
// the exposure does not lift the dark between them to daylight.
// Needs frame.wgsl.

@group(1) @binding(0) var color_resolved: texture_2d<f32>;
@group(1) @binding(1) var<storage, read_write> exposure_meter: array<f32>;

const METER_SIDE: u32 = 8u;
const METER_THREADS: u32 = 64u;

// Samples along a side of a patch, and the side of a patch as a share of the
// image.
const METER_PATCH_SAMPLES: u32 = 32u;
const METER_PATCH_SIZE: f32 = 0.25;
const METER_PATCHES: u32 = 5u;

// The brightest a sample counts as, so that one pixel of a lamp or the sun
// does not decide the exposure.
const METER_MAX_BRIGHTNESS: f32 = 64.0;

var<workgroup> meter_sums: array<f32, 64>;

// The middle of patch `index` in the unit square, and its weight.
fn meter_patch(index: u32) -> vec3<f32> {
    if (index == 0u) {
        return vec3<f32>(0.5, 0.5, 0.4);
    }
    let corner = index - 1u;
    return vec3<f32>(0.25 + 0.5 * f32(corner & 1u), 0.25 + 0.5 * f32(corner >> 1u), 0.15);
}

// The brightness the exposure follows of a colour.
fn meter_brightness(color: vec3<f32>) -> f32 {
    return min(dot(max(color, vec3<f32>(0.0)), vec3<f32>(0.3, 0.4, 0.3)), METER_MAX_BRIGHTNESS);
}

// Writes the weighted brightness of the patches and a written flag to the meter.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(local_invocation_id) thread_id: vec3<u32>) {
    let lane = thread_id.y * METER_SIDE + thread_id.x;
    let extent = vec2<f32>(frame.extent);
    let block = METER_PATCH_SAMPLES / METER_SIDE;
    var sum = 0.0;
    for (var index = 0u; index < METER_PATCHES; index++) {
        let area = meter_patch(index);
        var total = 0.0;
        for (var row = 0u; row < block; row++) {
            for (var column = 0u; column < block; column++) {
                let cell = vec2<f32>(vec2<u32>(thread_id.x * block + column, thread_id.y * block + row));
                let unit = area.xy + ((cell + 0.5) / f32(METER_PATCH_SAMPLES) - 0.5) * METER_PATCH_SIZE;
                let pixel = min(vec2<i32>(unit * extent), vec2<i32>(frame.extent) - 1);
                total += meter_brightness(textureLoad(color_resolved, pixel, 0).rgb);
            }
        }
        sum += total * area.z;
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
        exposure_meter[0] = meter_sums[0] / f32(METER_PATCH_SAMPLES * METER_PATCH_SAMPLES);
        exposure_meter[1] = 1.0;
    }
}
