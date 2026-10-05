// Bloom upsample: blends a level with a filtered coarser one.

@group(1) @binding(0) var low_color: texture_2d<f32>;
@group(1) @binding(1) var high_color: texture_2d<f32>;
@group(1) @binding(2) var output_color: texture_storage_2d<rgba16float, write>;

// The tent-filtered coarser level at `coordinate`.
fn blurred_low(coordinate: vec2<f32>, size: vec2<i32>) -> vec3<f32> {
    let base = vec2<i32>(floor(coordinate));
    let fraction = coordinate - vec2<f32>(base);
    var sum = vec3<f32>(0.0);
    var weight_sum = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let weight = (1.0 - abs(f32(x) - fraction.x) * 0.5) * (1.0 - abs(f32(y) - fraction.y) * 0.5);
            sum += textureLoad(low_color, clamp(base + vec2<i32>(x, y), vec2<i32>(0), size - 1), 0).rgb * weight;
            weight_sum += weight;
        }
    }
    return sum / weight_sum;
}

// Blends a level with the filtered coarser level.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let low_size = vec2<u32>(textureDimensions(low_color));
    let output_size = vec2<u32>(textureDimensions(output_color));
    if (any(thread_id.xy >= output_size)) {
        return;
    }
    let coordinate = (vec2<f32>(thread_id.xy) + 0.5) * (vec2<f32>(low_size) / vec2<f32>(output_size)) - 0.5;
    let color = mix(textureLoad(high_color, vec2<i32>(thread_id.xy), 0).rgb, blurred_low(coordinate, vec2<i32>(low_size)), 0.5);
    textureStore(output_color, vec2<i32>(thread_id.xy), vec4<f32>(color, 1.0));
}
