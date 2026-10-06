// Height fog: extinction, phase function and the view ray of a pixel.
// Needs frame.wgsl.

const FOG_PI: f32 = 3.14159265;

fn fog_sigma(p: vec3<f32>) -> f32 {
    return frame.fog_density * exp(-max(p.y - frame.fog_height, 0.0) * frame.fog_falloff);
}

fn fog_phase(cos_theta: f32) -> f32 {
    let g = frame.fog_anisotropy;
    let denominator = max(1.0 + g * g - 2.0 * g * cos_theta, 1e-4);
    return (1.0 - g * g) / (4.0 * FOG_PI * denominator * sqrt(denominator));
}

// A per-pixel hash in [0, 1) that has no lattice structure.
fn fog_pixel_hash(pixel: vec2<u32>, salt: u32) -> f32 {
    var state = pixel.x * 747796405u + pixel.y * 2891336453u + salt * 277803737u;
    state = (state ^ (state >> 16u)) * 2246822519u;
    state = (state ^ (state >> 13u)) * 3266489917u;
    state = state ^ (state >> 16u);
    return f32(state >> 8u) / 16777216.0;
}

// A per-pixel sample in [0, 1) that decorrelates neighbouring pixels and
// spreads each pixel's samples evenly over successive frames.
fn fog_noise(pixel: vec2<u32>, salt: u32) -> f32 {
    let frame_step = (frame.frame_index + salt * 1237u) & 4095u;
    return fract(fog_pixel_hash(pixel, salt) + f32(frame_step) * 0.7548776662);
}
