// The ACES filmic curve, preserving the hue of bright colours.

const ACES_INPUT_SCALE: f32 = 0.6;

// The Narkowicz ACES fit, applied per channel.
fn aces(color: vec3<f32>) -> vec3<f32> {
    let x = color * ACES_INPUT_SCALE;
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

// The ACES fit of the brightest channel, applied equally to every channel.
fn aces_preserving_hue(color: vec3<f32>) -> vec3<f32> {
    let peak = max(max(color.r, color.g), color.b);
    if (peak <= 1e-6) {
        return vec3<f32>(0.0);
    }
    let mapped = aces(vec3<f32>(peak)).r;
    return color * (mapped / peak);
}

// One minus the exponential of the negated colour: linear near black, with a
// shoulder that nears one and never clips.
fn exponential_curve(color: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(1.0) - exp(-max(color, vec3<f32>(0.0)));
}

// The sRGB transfer function of a linear colour.
fn srgb_encode(linear: vec3<f32>) -> vec3<f32> {
    let c = clamp(linear, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}
