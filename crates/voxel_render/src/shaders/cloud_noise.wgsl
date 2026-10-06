// Generates the shape, detail and weather noise the clouds sample.

struct NoiseParams {
    mode: u32,
    size: u32,
    padding: vec2<u32>,
}

@group(1) @binding(0) var shape_noise: texture_storage_3d<rgba8unorm, write>;
@group(1) @binding(1) var detail_noise: texture_storage_3d<rgba8unorm, write>;
@group(1) @binding(2) var weather_noise: texture_storage_2d<rgba8unorm, write>;
@group(2) @binding(0) var<uniform> noise_params: NoiseParams;

const NOISE_SHAPE: u32 = 0u;
const NOISE_DETAIL: u32 = 1u;

fn pcg3(input: vec3<u32>) -> vec3<u32> {
    var v = input * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

fn hash3(cell: vec3<i32>, period: i32) -> vec3<f32> {
    let wrapped = vec3<u32>(cell + period) % vec3<u32>(u32(period));
    return vec3<f32>(pcg3(wrapped)) / 4294967296.0;
}

fn worley(p: vec3<f32>, cells: i32) -> f32 {
    let q = p * f32(cells);
    let base = vec3<i32>(floor(q));
    let f = q - vec3<f32>(base);
    var nearest = 1e9;
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let offset = vec3<i32>(x, y, z);
                let feature = vec3<f32>(offset) + hash3(base + offset, cells);
                let delta = feature - f;
                nearest = min(nearest, dot(delta, delta));
            }
        }
    }
    return 1.0 - saturate(sqrt(nearest));
}

fn worley_fbm(p: vec3<f32>, cells: i32) -> f32 {
    return worley(p, cells) * 0.625 + worley(p, cells * 2) * 0.25 + worley(p, cells * 4) * 0.125;
}

fn gradient(cell: vec3<i32>, period: i32) -> vec3<f32> {
    return normalize(hash3(cell, period) * 2.0 - 1.0 + 1e-5);
}

fn perlin(p: vec3<f32>, period: i32) -> f32 {
    let q = p * f32(period);
    let base = vec3<i32>(floor(q));
    let f = q - vec3<f32>(base);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var corners: array<f32, 8>;
    for (var i = 0; i < 8; i++) {
        let offset = vec3<i32>(i & 1, (i >> 1) & 1, (i >> 2) & 1);
        corners[i] = dot(gradient(base + offset, period), f - vec3<f32>(offset));
    }
    let x00 = mix(corners[0], corners[1], u.x);
    let x10 = mix(corners[2], corners[3], u.x);
    let x01 = mix(corners[4], corners[5], u.x);
    let x11 = mix(corners[6], corners[7], u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

fn perlin_fbm(p: vec3<f32>, period: i32, octaves: i32) -> f32 {
    var sum = 0.0;
    var amplitude = 1.0;
    var total = 0.0;
    for (var octave = 0; octave < octaves; octave++) {
        sum += perlin(p, period << u32(octave)) * amplitude;
        total += amplitude;
        amplitude *= 0.5;
    }
    return saturate(sum / total * 1.2 + 0.5);
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= vec2<u32>(noise_params.size))) {
        return;
    }
    if (noise_params.mode == NOISE_SHAPE) {
        if (id.z >= noise_params.size) {
            return;
        }
        let p = (vec3<f32>(id) + 0.5) / f32(noise_params.size);
        let value = perlin_fbm(p, 4, 4);
        let cellular = worley_fbm(p, 4);
        textureStore(shape_noise, vec3<i32>(id), vec4<f32>(
            cellular + value * (1.0 - cellular), worley_fbm(p, 4), worley_fbm(p, 8), worley_fbm(p, 16)));
        return;
    }
    if (noise_params.mode == NOISE_DETAIL) {
        if (id.z >= noise_params.size) {
            return;
        }
        let p = (vec3<f32>(id) + 0.5) / f32(noise_params.size);
        textureStore(detail_noise, vec3<i32>(id), vec4<f32>(worley_fbm(p, 2), worley_fbm(p, 4), worley_fbm(p, 8), 1.0));
        return;
    }
    if (id.z != 0u) {
        return;
    }
    let p = vec3<f32>((vec2<f32>(id.xy) + 0.5) / f32(noise_params.size), 0.0);
    let coverage = perlin_fbm(p, 4, 4);
    let cellular = worley_fbm(p, 10);
    textureStore(weather_noise, vec2<i32>(id.xy), vec4<f32>(
        saturate(cellular * 0.8 + coverage * 0.35 - 0.1), perlin_fbm(p + vec3<f32>(0.0, 0.0, 0.5), 2, 3), 0.0, 1.0));
}
