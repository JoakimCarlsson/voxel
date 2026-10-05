// Low-discrepancy per-pixel noise and sampling helpers. Needs frame.wgsl.

const NOISE_PI: f32 = 3.14159265358979;
const R2_STEP: vec2<f32> = vec2<f32>(0.7548776662, 0.5698402910);
const ROBERTS_A: u32 = 3518319155u;
const ROBERTS_B: u32 = 2882110345u;
const ROBERTS_C: u32 = 2360945575u;
const SALT_LATTICE_STEP: vec2<u32> = vec2<u32>(107u, 239u);
const SALT_FRAME_STEP: u32 = 1237u;
const FRAME_PERIOD_MASK: u32 = 4095u;

fn r2_lattice(pixel: vec2<u32>) -> vec2<f32> {
    let lattice = vec2<u32>(
        pixel.x * ROBERTS_A + pixel.y * ROBERTS_B,
        pixel.x * ROBERTS_B + pixel.y * ROBERTS_C,
    );
    return vec2<f32>(lattice >> vec2<u32>(8u)) / 16777216.0;
}

fn rand2(pixel: vec2<u32>, salt: u32) -> vec2<f32> {
    let frame_step = (frame.frame_index + salt * SALT_FRAME_STEP) & FRAME_PERIOD_MASK;
    return fract(r2_lattice(pixel + salt * SALT_LATTICE_STEP) + f32(frame_step) * R2_STEP);
}

fn disc_sample(u: vec2<f32>) -> vec2<f32> {
    let offset = 2.0 * u - 1.0;
    if (offset.x == 0.0 && offset.y == 0.0) {
        return vec2<f32>(0.0);
    }
    var radius: f32;
    var phi: f32;
    if (abs(offset.x) > abs(offset.y)) {
        radius = offset.x;
        phi = (NOISE_PI / 4.0) * (offset.y / offset.x);
    } else {
        radius = offset.y;
        phi = NOISE_PI / 2.0 - (NOISE_PI / 4.0) * (offset.x / offset.y);
    }
    return radius * vec2<f32>(cos(phi), sin(phi));
}

struct Tangents {
    tangent: vec3<f32>,
    bitangent: vec3<f32>,
}

fn tangent_frame(normal: vec3<f32>) -> Tangents {
    let helper = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(normal.x) > 0.9);
    let tangent = normalize(cross(helper, normal));
    return Tangents(tangent, cross(normal, tangent));
}

fn cosine_hemisphere(u: vec2<f32>, normal: vec3<f32>) -> vec3<f32> {
    let d = disc_sample(u);
    let z = sqrt(max(0.0, 1.0 - dot(d, d)));
    let frame_axes = tangent_frame(normal);
    return normalize(frame_axes.tangent * d.x + frame_axes.bitangent * d.y + normal * z);
}
