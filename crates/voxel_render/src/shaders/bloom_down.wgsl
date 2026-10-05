// Bloom downsample: the first level extracts bright pixels with a soft knee.
// Needs frame.wgsl.

struct Params {
    threshold: f32,
    extract_bright: u32,
    padding: vec2<u32>,
}

@group(1) @binding(0) var source_color: texture_2d<f32>;
@group(1) @binding(1) var output_color: texture_storage_2d<rgba16float, write>;
@group(2) @binding(0) var<uniform> params: Params;

// The colour at `pixel`, reduced to its part above the soft-knee threshold on the extracting level.
fn filtered_color(pixel: vec2<i32>, source_size: vec2<i32>) -> vec3<f32> {
    let color = max(textureLoad(source_color, clamp(pixel, vec2<i32>(0), source_size - 1), 0).rgb, vec3<f32>(0.0));
    if (params.extract_bright == 0u) {
        return color;
    }
    let lum = luminance(color);
    let knee = max(params.threshold * 0.5, 0.01);
    let soft = clamp(lum - params.threshold + knee, 0.0, 2.0 * knee);
    let contribution = max(lum - params.threshold, soft * soft / (4.0 * knee));
    return color * (contribution / max(lum, 1e-4));
}

// Downsamples a 2x2 block of the source level.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let source_size = vec2<i32>(textureDimensions(source_color));
    let output_size = vec2<u32>(textureDimensions(output_color));
    if (any(thread_id.xy >= output_size)) {
        return;
    }
    let origin = vec2<i32>(thread_id.xy) * 2;
    let color = (filtered_color(origin, source_size)
        + filtered_color(origin + vec2<i32>(1, 0), source_size)
        + filtered_color(origin + vec2<i32>(0, 1), source_size)
        + filtered_color(origin + vec2<i32>(1, 1), source_size)) * 0.25;
    textureStore(output_color, vec2<i32>(thread_id.xy), vec4<f32>(color, 1.0));
}
