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
