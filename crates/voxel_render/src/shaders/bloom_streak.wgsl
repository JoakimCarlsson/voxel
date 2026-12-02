// The streak of the bloom: the blurred bright parts of the image smeared
// sideways, the red less far than the green and the blue further, as a lens
// with a horizontal flare does it, and mixed half and half with the bloom it
// was made from. The tone map adds the result to the image.

@group(1) @binding(0) var bloom_color: texture_2d<f32>;
@group(1) @binding(1) var output_color: texture_storage_2d<rgba16float, write>;

const STREAK_STEPS: i32 = 4;

// Pixels of the bloom image between two taps of the green channel.
const STREAK_SPACING: f32 = 4.0;

// How far the taps of each channel lie apart against those of the green.
const STREAK_SPREAD: vec3<f32> = vec3<f32>(0.7, 1.0, 1.3);

// The share of the result the streak makes up.
const STREAK_SHARE: f32 = 0.5;

// The bloom `offset` pixels to the side of `pixel`, linearly interpolated.
fn bloom_beside(pixel: vec2<i32>, offset: f32, last: vec2<i32>) -> vec3<f32> {
    let whole = floor(offset);
    let base = pixel + vec2<i32>(i32(whole), 0);
    let a = textureLoad(bloom_color, clamp(base, vec2<i32>(0), last), 0).rgb;
    let b = textureLoad(bloom_color, clamp(base + vec2<i32>(1, 0), vec2<i32>(0), last), 0).rgb;
    return mix(a, b, offset - whole);
}

// Writes the bloom of a pixel with its streak.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let size = vec2<u32>(textureDimensions(output_color));
    if (any(thread_id.xy >= size)) {
        return;
    }
    let pixel = vec2<i32>(thread_id.xy);
    let last = vec2<i32>(size) - 1;
    var streak = vec3<f32>(0.0);
    var total = 0.0;
    for (var step = -STREAK_STEPS; step < STREAK_STEPS; step++) {
        let fade = 1.0 - abs(f32(step)) / f32(STREAK_STEPS + 1);
        let weight = fade * fade;
        let reach = f32(step) * STREAK_SPACING * STREAK_SPREAD;
        streak += vec3<f32>(
            bloom_beside(pixel, reach.r, last).r,
            bloom_beside(pixel, reach.g, last).g,
            bloom_beside(pixel, reach.b, last).b,
        ) * weight;
        total += weight;
    }
    let bloom = textureLoad(bloom_color, pixel, 0).rgb;
    textureStore(output_color, pixel, vec4<f32>(mix(bloom, streak / total, STREAK_SHARE), 1.0));
}
