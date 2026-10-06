// The ACES filmic curve, with a hue-preserving highlight roll-off.

const ACES_INPUT_SCALE: f32 = 0.6;
const HUE_ROLLOFF_STOPS: f32 = 5.0;

// The Narkowicz ACES fit, applied per channel.
fn aces(color: vec3<f32>) -> vec3<f32> {
    let x = color * ACES_INPUT_SCALE;
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

// The ACES fit of the brightest channel, rolling towards the per-channel fit over the stops above the display range.
fn aces_preserving_hue(color: vec3<f32>) -> vec3<f32> {
    let peak = max(max(color.r, color.g), color.b);
    if (peak <= 1e-6) {
        return vec3<f32>(0.0);
    }
    let mapped = aces(vec3<f32>(peak)).r;
    let highlight = saturate(log2(max(peak * ACES_INPUT_SCALE, 1.0)) / HUE_ROLLOFF_STOPS);
    return mix(color * (mapped / peak), aces(color), highlight);
}

// The sRGB transfer function of a linear colour.
fn srgb_encode(linear: vec3<f32>) -> vec3<f32> {
    let c = clamp(linear, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}
