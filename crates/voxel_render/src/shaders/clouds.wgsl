// Procedural clouds: layer shape, density, phase and light depth.
// Needs frame.wgsl and atmosphere.wgsl.

@group(1) @binding(0) var cloud_shape_noise: texture_3d<f32>;
@group(1) @binding(1) var cloud_detail_noise: texture_3d<f32>;
@group(1) @binding(2) var cloud_weather_noise: texture_2d<f32>;
@group(1) @binding(3) var cloud_sampler: sampler;

const CLOUD_MAX_DISTANCE_M: f32 = 60000.0;
const CLOUD_DETAIL_WIND: f32 = 1.6;
const CLOUD_LIGHT_STEPS: u32 = 6u;
const CLOUD_OCTAVES: u32 = 3u;
const CLOUD_DETAIL_EROSION: f32 = 0.6;
const CLOUD_COVERAGE_BAND: f32 = 0.7;
const CLOUD_COVERAGE_CURVE: f32 = 0.65;
const CLOUD_OVERCAST_START: f32 = 0.75;
const CLOUD_OVERCAST_REACH: f32 = 0.8;
const CLOUD_EDGE_SHARPNESS: f32 = 1.2;

struct CloudWeather {
    coverage: f32,
    kind: f32,
}

fn cloud_remap(value: f32, low: f32, high: f32, new_low: f32, new_high: f32) -> f32 {
    return new_low + (value - low) * (new_high - new_low) / (high - low);
}

fn cloud_height_profile(height: f32, kind: f32) -> f32 {
    let base = smoothstep(0.0, mix(0.12, 0.06, kind), height);
    let top_start = mix(0.08, 0.15, kind);
    let top_end = mix(0.3, 1.0, kind);
    let top = saturate(cloud_remap(height, top_start, top_end, 1.0, 0.0));
    return base * sqrt(top);
}

fn cloud_weather(position: vec2<f32>) -> CloudWeather {
    let weather = textureSampleLevel(
        cloud_weather_noise, cloud_sampler, (position - frame.cloud_offset.xz) / frame.cloud_weather_scale, 0.0);
    let threshold = 1.0 - pow(frame.cloud_coverage, CLOUD_COVERAGE_CURVE)
        - CLOUD_OVERCAST_REACH * smoothstep(CLOUD_OVERCAST_START, 1.0, frame.cloud_coverage);
    var result: CloudWeather;
    result.coverage = saturate(cloud_remap(weather.r, threshold, threshold + CLOUD_COVERAGE_BAND, 0.0, 1.0));
    result.kind = saturate(frame.cloud_type + (weather.g - 0.5) * 0.5);
    return result;
}

fn cloud_density(position: vec3<f32>, height: f32, detailed: bool) -> f32 {
    if (height <= 0.0 || height >= 1.0) {
        return 0.0;
    }
    let weather = cloud_weather(position.xz);
    let profile = cloud_height_profile(height, weather.kind) * weather.coverage;
    if (profile <= 0.0) {
        return 0.0;
    }
    let shape = textureSampleLevel(
        cloud_shape_noise, cloud_sampler, (position - frame.cloud_offset) / frame.cloud_shape_scale, 0.0);
    let shape_fbm = shape.g * 0.625 + shape.b * 0.25 + shape.a * 0.125;
    var noise = saturate(cloud_remap(shape.r, shape_fbm - 1.0, 1.0, 0.0, 1.0));
    if (detailed) {
        let detail_position = (position - frame.cloud_offset * CLOUD_DETAIL_WIND) / frame.cloud_detail_scale;
        let detail = textureSampleLevel(cloud_detail_noise, cloud_sampler, detail_position, 0.0).rgb;
        let detail_fbm = detail.r * 0.625 + detail.g * 0.25 + detail.b * 0.125;
        let erosion = mix(detail_fbm, 1.0 - detail_fbm, saturate(height * 3.0)) * CLOUD_DETAIL_EROSION * frame.cloud_erosion;
        noise = saturate(cloud_remap(noise, erosion, 1.0, 0.0, 1.0));
    }
    return saturate((noise - (1.0 - profile)) * CLOUD_EDGE_SHARPNESS);
}

fn cloud_extinction(density: f32) -> f32 {
    return density * frame.cloud_density * frame.cloud_extinction_scale;
}

fn cloud_layer_height(altitude_km: f32) -> f32 {
    return (altitude_km - frame.cloud_bottom) / frame.cloud_thickness;
}

fn cloud_sphere_exit(radius: f32, mu: f32, sphere: f32) -> f32 {
    let projected = radius * mu;
    let discriminant = projected * projected + (sphere - radius) * (sphere + radius);
    return -projected + sqrt(max(discriminant, 0.0));
}

fn cloud_hg(cosine: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denominator = 1.0 + g2 - 2.0 * g * cosine;
    return (1.0 - g2) / (4.0 * PI * denominator * sqrt(denominator));
}

fn cloud_phase(cosine: f32, eccentricity: f32) -> f32 {
    return mix(
        cloud_hg(cosine, frame.cloud_forward_g * eccentricity),
        cloud_hg(cosine, frame.cloud_back_g * eccentricity),
        frame.cloud_back_weight);
}

fn cloud_light_depth(position: vec3<f32>, altitude_m: f32, towards: vec3<f32>) -> f32 {
    let thickness_m = frame.cloud_thickness * 1000.0;
    let step_length = thickness_m / (f32(CLOUD_LIGHT_STEPS) * max(towards.y, 0.25));
    var depth = 0.0;
    for (var index = 0u; index < CLOUD_LIGHT_STEPS; index++) {
        let distance = step_length * (f32(index) + 0.5);
        let sample_position = position + towards * distance;
        let sample_altitude = altitude_m + towards.y * distance;
        let height = cloud_layer_height(sample_altitude * 0.001);
        depth += cloud_extinction(cloud_density(
            vec3<f32>(sample_position.x, sample_altitude, sample_position.z), height, index < 2u)) * step_length;
    }
    return depth;
}
