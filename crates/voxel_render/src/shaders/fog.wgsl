// Height fog: full density below the fog height and falling exponentially
// above it, its optical depth along a ray in closed form, the ambient-lit fog
// colour, the phase function, per-froxel noise and the froxel volume's
// mapping between cells and the world. Needs frame.wgsl.

const FOG_PI: f32 = 3.14159265;
const FOG_FALLOFF_THRESHOLD: f32 = 0.01;

fn fog_sigma(p: vec3<f32>) -> f32 {
    return frame.fog_density * exp(-max(p.y - frame.fog_height, 0.0) * frame.fog_falloff);
}

// The optical depth over `distance` metres of a straight path from height
// `start_y` to `end_y`, both at or above the fog height: the density at the
// lower end times the distance and the mean of the exponential decay over the
// height spanned, with its Taylor series near level.
fn fog_depth_above(start_y: f32, end_y: f32, distance: f32) -> f32 {
    let lower = frame.fog_density * exp(-(min(start_y, end_y) - frame.fog_height) * frame.fog_falloff);
    let span = frame.fog_falloff * abs(end_y - start_y);
    if (span > FOG_FALLOFF_THRESHOLD) {
        return distance * lower * (1.0 - exp(-span)) / span;
    }
    return distance * lower * (1.0 - span * 0.5);
}

// The optical depth from `start` along the unit `direction` over `distance`,
// split where the path crosses the fog height.
fn fog_optical_depth(start: vec3<f32>, direction: vec3<f32>, distance: f32) -> f32 {
    let height = frame.fog_height;
    let start_y = start.y;
    let end_y = start.y + direction.y * distance;
    if (start_y <= height && end_y <= height) {
        return frame.fog_density * distance;
    }
    if (start_y >= height && end_y >= height) {
        return fog_depth_above(start_y, end_y, distance);
    }
    let crossing = (height - start_y) / direction.y;
    if (start_y < height) {
        return frame.fog_density * crossing + fog_depth_above(height, end_y, distance - crossing);
    }
    return fog_depth_above(start_y, height, crossing) + frame.fog_density * (distance - crossing);
}

// The share of light that crosses the fog from `start` along `direction` over `distance`.
fn fog_transmittance(start: vec3<f32>, direction: vec3<f32>, distance: f32) -> f32 {
    return exp(-fog_optical_depth(start, direction, distance));
}

// How far fog reaches along a pixel ray that hits a surface at `distance`, or the sky when it is not positive.
fn fog_reach(distance: f32) -> f32 {
    return select(frame.fog_distance, min(distance, frame.fog_distance), distance > 0.0);
}

// The colour the fog fades to: its albedo under the ambient light.
fn fog_radiance() -> vec3<f32> {
    return frame.fog_color * frame.ambient * (frame.fog_ambient / FOG_PI);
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

// Cells of the froxel volume across, down and in depth.
const FROXEL_DIMS: vec3<u32> = vec3<u32>(160u, 90u, 64u);

// The distance along a view ray of the froxel depth `w`, from 0 at the camera
// to 1 at the fog distance, quadratic so slices are thin near the camera.
fn froxel_distance(w: f32) -> f32 {
    return frame.fog_distance * w * w;
}

// The froxel depth of `distance` along a view ray: the inverse of `froxel_distance`.
fn froxel_depth(distance: f32) -> f32 {
    return sqrt(max(distance, 0.0) / max(frame.fog_distance, 1e-4));
}

// The camera ray through `uv` of the screen, with v down, without projection jitter.
fn froxel_ray(uv: vec2<f32>) -> Ray {
    let ndc = uv * 2.0 - 1.0;
    return camera_ray(vec2<f32>(ndc.x, -ndc.y));
}

// `volume` read at the continuous cell coordinate `cell`, where integers are
// cell centres, interpolated between the eight nearest cells and clamped to the volume.
fn froxel_trilinear(volume: texture_3d<f32>, cell: vec3<f32>) -> vec4<f32> {
    let last = vec3<i32>(FROXEL_DIMS) - 1;
    let base = vec3<i32>(floor(cell));
    let f = cell - vec3<f32>(base);
    var sum = vec4<f32>(0.0);
    for (var index = 0u; index < 8u; index++) {
        let corner = vec3<u32>(index & 1u, (index >> 1u) & 1u, index >> 2u);
        let tap = clamp(base + vec3<i32>(corner), vec3<i32>(0), last);
        let weights = select(1.0 - f, f, corner == vec3<u32>(1u));
        sum += textureLoad(volume, tap, 0) * (weights.x * weights.y * weights.z);
    }
    return sum;
}
