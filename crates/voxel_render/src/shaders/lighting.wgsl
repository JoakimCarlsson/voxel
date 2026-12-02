// Light falloff and the GGX specular lobe.

// The light every surface receives whatever hides the sky from it, per unit
// of surface colour, so that a closed room is dim and not black.
const CONSTANT_LIGHT: vec3<f32> = vec3<f32>(0.00275, 0.003, 0.00325);

// What the squared distance to a local light is taken as at the least, added
// to it: half a metre, so that a surface a hand from a lamp is bright
// and not blown out.
const LIGHT_NEAR_SQUARED: f32 = 0.25;

// Inverse square falloff, softened by LIGHT_NEAR_SQUARED beside the light,
// times a smooth window that reaches zero at the light range.
fn windowed_inverse_square(distance_squared: f32, inv_range_sq: f32) -> f32 {
    let factor = distance_squared * inv_range_sq;
    let window = max(1.0 - factor * factor, 0.0);
    return window * window / (distance_squared + LIGHT_NEAR_SQUARED);
}

// Squared, clamped linear ramp of the cosine angle between the outer and inner cone edges.
fn spot_cone(cos_angle: f32, scale: f32, offset: f32) -> f32 {
    let ramp = clamp(cos_angle * scale + offset, 0.0, 1.0);
    return ramp * ramp;
}

// The GGX normal distribution for a perceptual roughness.
fn d_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * d * d, 1e-6);
}

// Roughness widened by the angular radius of an area light.
fn widened_roughness(roughness: f32, angular_radius: f32) -> f32 {
    return sqrt(saturate(roughness * roughness + 0.5 * angular_radius));
}

// The Schlick-Smith geometry term for the view and light directions.
fn g_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = r * r * 0.125;
    let gv = n_dot_v / (n_dot_v * (1.0 - k) + k);
    let gl = n_dot_l / (n_dot_l * (1.0 - k) + k);
    return gv * gl;
}

// The GGX specular lobe towards `to_light`, with the distribution evaluated at `lobe_roughness`.
fn specular_lobe(
    normal: vec3<f32>,
    view: vec3<f32>,
    to_light: vec3<f32>,
    n_dot_v: f32,
    n_dot_l: f32,
    roughness: f32,
    lobe_roughness: f32,
) -> f32 {
    let half_vector = normalize(to_light + view);
    let n_dot_h = max(dot(normal, half_vector), 0.0);
    return d_ggx(n_dot_h, lobe_roughness) * g_smith(n_dot_v, n_dot_l, roughness) / (4.0 * n_dot_v * n_dot_l);
}
