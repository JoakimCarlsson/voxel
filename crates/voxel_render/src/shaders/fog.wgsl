// Height fog: full density below the fog height and falling exponentially
// above it, its optical depth along a ray in closed form, the ambient-lit fog
// colour, the phase function and per-pixel noise. Needs frame.wgsl.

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

// The distance along a straight path from height `start_y`, climbing
// `direction_y` per metre and wholly on one side of the fog height, at which
// the optical depth reaches `depth`.
fn fog_segment_distance(start_y: f32, direction_y: f32, above: bool, depth: f32) -> f32 {
    if (!above) {
        return depth / frame.fog_density;
    }
    let density = frame.fog_density * exp(-(start_y - frame.fog_height) * frame.fog_falloff);
    let rate = frame.fog_falloff * direction_y;
    if (abs(rate) < 1e-6) {
        return depth / density;
    }
    return -log(max(1.0 - depth * rate / density, 1e-6)) / rate;
}

// The distance from `start` along the unit `direction`, within `distance`, at
// which the optical depth reaches `depth`: the inverse of `fog_optical_depth`.
fn fog_distance_at_depth(start: vec3<f32>, direction: vec3<f32>, distance: f32, depth: f32) -> f32 {
    let above = start.y >= frame.fog_height;
    let crossing = select(-1.0, (frame.fog_height - start.y) / direction.y, direction.y != 0.0);
    if (crossing > 0.0 && crossing < distance) {
        let first = fog_optical_depth(start, direction, crossing);
        if (depth <= first) {
            return fog_segment_distance(start.y, direction.y, above, depth);
        }
        return crossing + fog_segment_distance(frame.fog_height, direction.y, !above, depth - first);
    }
    return min(fog_segment_distance(start.y, direction.y, above, depth), distance);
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
