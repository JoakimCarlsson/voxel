// Surface weather: wetness, puddles and snow on the surfaces the primary pass
// finds. Needs frame.wgsl and cover.wgsl.

const SNOW_SIDE_THRESHOLD: f32 = 0.55;
const PUDDLE_DARKENING: f32 = 0.55;
const WET_GLOSS: f32 = 0.2;

// The roughness of standing water: not quite a mirror, since rain and wind
// ripple it, so a lamp shows in it as a soft blur.
const PUDDLE_ROUGHNESS: f32 = 0.06;
const WET_DARKENING: f32 = 0.5;

// A 32-bit integer hash.
fn weather_hash(input: u32) -> u32 {
    var value = input;
    value ^= value >> 16u;
    value *= 0x7feb352du;
    value ^= value >> 15u;
    value *= 0x846ca68bu;
    value ^= value >> 16u;
    return value;
}

// A hash of `value` in [0, 1).
fn weather_unit(value: u32) -> f32 {
    return f32(weather_hash(value) >> 8u) / 16777216.0;
}

// A hash of the cell and salt in [0, 1).
fn weather_unit3(cell: vec3<i32>, salt: u32) -> f32 {
    return weather_unit((u32(cell.x) * 73856093u) ^ (u32(cell.y) * 19349663u) ^ (u32(cell.z) * 83492791u) ^ weather_hash(salt));
}

// Smooth value noise over unit cells.
fn weather_noise2(p: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = p - vec2<f32>(cell);
    let u = f * f * (3.0 - 2.0 * f);
    let a = weather_unit3(vec3<i32>(cell, 0), 11u);
    let b = weather_unit3(vec3<i32>(cell + vec2<i32>(1, 0), 0), 11u);
    let c = weather_unit3(vec3<i32>(cell + vec2<i32>(0, 1), 0), 11u);
    let d = weather_unit3(vec3<i32>(cell + vec2<i32>(1, 1), 0), 11u);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

struct SurfaceWeatherIn {
    position: vec3<f32>,
    normal: vec3<f32>,
    voxel: vec3<i32>,
    transmission: f32,
}

struct Weathered {
    albedo: vec4<f32>,
    material: vec2<f32>,
}

// The albedo and roughness and metallic pair of a surface after wetness, puddles and snow.
fn apply_surface_weather(surface: SurfaceWeatherIn, albedo_in: vec4<f32>, material_in: vec2<f32>) -> Weathered {
    var result = Weathered(albedo_in, material_in);
    if ((frame.weather_flags & WEATHER_FLAG_SURFACE) == 0u) {
        return result;
    }
    let exposed = cover_exposure(surface.position, surface.normal);
    let roughness = material_in.x;
    let metallic = material_in.y;
    let porosity = (1.0 - metallic) * saturate(roughness * 1.25);
    let top = surface.normal.y > 0.7;

    var wet = frame.wetness * mix(frame.covered_wetness, 1.0, exposed);
    if (top && exposed > 0.5 && frame.puddles > 0.0) {
        let noise = 0.65 * weather_noise2(surface.position.xz * 0.5) + 0.35 * weather_noise2(surface.position.xz * 1.7);
        let threshold = 1.0 - frame.puddles * 0.75;
        let puddle = smoothstep(threshold, threshold + 0.06, noise);
        if (puddle > 0.0) {
            wet = max(wet, puddle);
            result.albedo = vec4<f32>(result.albedo.rgb * mix(1.0, PUDDLE_DARKENING, puddle), result.albedo.a);
            result.material.x = mix(result.material.x, PUDDLE_ROUGHNESS, puddle);
        }
    }
    if (wet > 0.0) {
        result.albedo = vec4<f32>(result.albedo.rgb * mix(1.0, WET_DARKENING, wet * porosity), result.albedo.a);
        result.material.x = mix(result.material.x, min(result.material.x, WET_GLOSS), wet * 0.85);
    }

    if (frame.snow_amount > 0.0 && exposed > 0.5 && surface.transmission <= 0.0
        && result.albedo.a < 0.5 && surface.normal.y > -0.3) {
        let patch_noise = weather_noise2(surface.position.xz * 0.35 + surface.position.y * 0.7);
        let chance = 0.65 * patch_noise + 0.35 * weather_unit3(surface.voxel, 97u);
        let covered_top = select(0.0, step(chance, frame.snow_amount * 1.25), top);
        let covered_side = step(chance, (frame.snow_amount - SNOW_SIDE_THRESHOLD) * 1.6);
        let covered = max(covered_top, covered_side);
        if (covered > 0.0) {
            let shade = 0.94 + 0.06 * weather_unit3(surface.voxel, 131u);
            result.albedo = vec4<f32>(frame.snow_color * shade, 0.0);
            result.material = vec2<f32>(0.85, 0.0);
        }
    }
    return result;
}
