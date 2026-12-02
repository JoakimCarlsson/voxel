// Bloom downsample: the first level extracts the bright pixels, the brightest
// of each block of four, by how far its strongest channel lies over the
// threshold and by no more than the ceiling, so a lamp blooms as much as a
// white wall in the sun and a light source however bright does not flood the
// image. Needs frame.wgsl.

struct Params {
    threshold: f32,
    extract_bright: u32,
    ceiling: f32,
    padding: u32,
}

// What the extracted brightness is multiplied by.
const BLOOM_GAIN: f32 = 3.0;

@group(1) @binding(0) var source_color: texture_2d<f32>;
@group(1) @binding(1) var output_color: texture_storage_2d<rgba16float, write>;
@group(2) @binding(0) var<uniform> params: Params;

// The colour at `pixel`, not below zero.
fn source_at(pixel: vec2<i32>, source_size: vec2<i32>) -> vec3<f32> {
    return max(textureLoad(source_color, clamp(pixel, vec2<i32>(0), source_size - 1), 0).rgb, vec3<f32>(0.0));
}

// The part of `color` that blooms: scaled to how far its strongest channel
// lies over the threshold, the ceiling at most.
fn bright_part(color: vec3<f32>) -> vec3<f32> {
    let peak = max(max(color.r, color.g), color.b) + 0.001;
    return color * (clamp(peak - params.threshold, 0.0, params.ceiling) / peak * BLOOM_GAIN);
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
    let a = source_at(origin, source_size);
    let b = source_at(origin + vec2<i32>(1, 0), source_size);
    let c = source_at(origin + vec2<i32>(0, 1), source_size);
    let d = source_at(origin + vec2<i32>(1, 1), source_size);
    var color = (a + b + c + d) * 0.25;
    if (params.extract_bright != 0u) {
        color = bright_part(max(max(a, b), max(c, d)));
    }
    textureStore(output_color, vec2<i32>(thread_id.xy), vec4<f32>(color, 1.0));
}
