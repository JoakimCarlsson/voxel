// One edge-stopping a-trous iteration over the filtered visibility.
// Needs frame.wgsl.

struct Params {
    step_size: i32,
}

@group(1) @binding(0) var filter_in: texture_2d<f32>;
@group(1) @binding(1) var filter_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(2) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(3) var gbuffer_surface: texture_2d<u32>;
@group(2) @binding(0) var<uniform> params: Params;

const KERNEL: array<f32, 2> = array<f32, 2>(0.5, 0.25);
const CONVERGED_SIGMA: f32 = 0.15;
const FRESH_SIGMA: f32 = 1.5;

// Filters one half resolution pixel with a 3x3 kernel spaced by the step size.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= visibility_extent())) {
        return;
    }
    let centre = textureLoad(filter_in, px, 0);
    let position = textureLoad(gbuffer_position, representative_pixel(px), 0);
    if (position.w <= 0.0) {
        textureStore(filter_out, px, centre);
        return;
    }
    let face = textureLoad(gbuffer_surface, representative_pixel(px), 0).x;
    let position_scale = 1.0 / (4.0 * frame.voxel_size * f32(params.step_size));
    let inverse_sigma = 1.0 / mix(CONVERGED_SIGMA, FRESH_SIGMA, centre.w);

    var sum = vec3<f32>(0.0);
    var weight_sum = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = px + vec2<i32>(x, y) * params.step_size;
            if (any(tap < vec2<i32>(0)) || any(vec2<u32>(tap) >= visibility_extent())) {
                continue;
            }
            let tap_pixel = representative_pixel(tap);
            let tap_position = textureLoad(gbuffer_position, tap_pixel, 0);
            if (tap_position.w <= 0.0 || textureLoad(gbuffer_surface, tap_pixel, 0).x != face) {
                continue;
            }
            let value = textureLoad(filter_in, tap, 0).xyz;
            let plane_weight = exp(-length(tap_position.xyz - position.xyz) * position_scale);
            let value_weight = exp(-abs(value - centre.xyz) * inverse_sigma);
            let weight = KERNEL[abs(x)] * KERNEL[abs(y)] * plane_weight * value_weight;
            sum += value * weight;
            weight_sum += weight;
        }
    }
    textureStore(filter_out, px, vec4<f32>(sum / max(weight_sum, vec3<f32>(1e-6)), centre.w));
}
