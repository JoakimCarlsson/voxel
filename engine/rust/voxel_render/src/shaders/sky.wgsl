// The sky seen along a direction: gradient or physical atmosphere, light
// discs and stars. Needs frame.wgsl and atmosphere.wgsl.

const STAR_CELLS: f32 = 160.0;
const STAR_DENSITY: f32 = 0.025;
const STAR_SIGMA: f32 = 0.0007;

fn gradient_sky(direction: vec3<f32>) -> vec3<f32> {
    let t = direction.y;
    var color: vec3<f32>;
    if (t >= 0.0) {
        color = mix(frame.sky_horizon, frame.sky_top, pow(t, 0.35));
    } else {
        color = mix(frame.sky_horizon, frame.sky_ground, pow(-t, 0.35));
    }
    return color * frame.sky_energy;
}

fn sky_disc(index: u32, direction: vec3<f32>) -> f32 {
    let radius = max(frame.sky_light_direction[index].w, 0.002);
    let cos_angle = dot(direction, frame.sky_light_direction[index].xyz);
    return smoothstep(cos(radius * 1.5 + 0.002), cos(radius), cos_angle);
}

fn star_hash(cell: vec3<i32>) -> u32 {
    var h = (u32(cell.x) * 73856093u) ^ (u32(cell.y) * 19349663u) ^ (u32(cell.z) * 83492791u);
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return h;
}

fn star_unit(h: u32) -> f32 {
    return f32(h >> 8u) / 16777216.0;
}

fn star_field(direction: vec3<f32>) -> vec3<f32> {
    let axis = frame.star_axis;
    let rotated = direction * frame.star_rotation_cos
        + cross(axis, direction) * frame.star_rotation_sin
        + axis * (dot(axis, direction) * (1.0 - frame.star_rotation_cos));
    let p = rotated * STAR_CELLS;
    let base = vec3<i32>(floor(p));
    var sum = vec3<f32>(0.0);
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let cell = base + vec3<i32>(x, y, z);
                var h = star_hash(cell);
                if (star_unit(h) > STAR_DENSITY) {
                    continue;
                }
                h = star_hash(vec3<i32>(i32(h), cell.x, cell.y));
                let jitter = vec3<f32>(star_unit(h), star_unit(h * 747796405u), star_unit(h * 2891336453u));
                let centre = vec3<f32>(cell) + 0.2 + 0.6 * jitter;
                if (abs(length(centre) - STAR_CELLS) > 0.5) {
                    continue;
                }
                let star = normalize(centre);
                let distance_sq = dot(rotated - star, rotated - star);
                let brightness = star_unit(h * 3266489917u);
                let magnitude = 0.03 + 6.0 * pow(brightness, 24.0);
                let tint = mix(vec3<f32>(1.0, 0.78, 0.6), vec3<f32>(0.7, 0.8, 1.0), jitter.x);
                sum += tint * magnitude * exp(-distance_sq / (2.0 * STAR_SIGMA * STAR_SIGMA));
            }
        }
    }
    return sum * frame.star_energy;
}

struct SkyParts {
    scattered: vec3<f32>,
    space: vec3<f32>,
}

fn sky_parts(direction: vec3<f32>) -> SkyParts {
    var parts: SkyParts;
    var transmittance = vec3<f32>(1.0);
    if (frame.sky_model == SKY_MODEL_PHYSICAL) {
        let view = atmosphere_view(direction);
        parts.scattered = view.radiance * frame.sky_energy;
        transmittance = view.transmittance;
    } else {
        parts.scattered = gradient_sky(direction);
    }
    var space = vec3<f32>(0.0);
    for (var i = 0u; i < frame.sky_light_count; i++) {
        space += frame.sky_light_radiance[i].rgb * sky_disc(i, direction);
    }
    if (frame.star_energy > 0.0) {
        space += star_field(direction);
    }
    parts.space = space * transmittance;
    return parts;
}

fn sky(direction: vec3<f32>) -> vec3<f32> {
    let parts = sky_parts(direction);
    return parts.scattered + parts.space;
}
