// Temporal resolve of the cloud march. Needs frame.wgsl.

@group(1) @binding(0) var current_light: texture_2d<f32>;
@group(1) @binding(1) var current_visibility: texture_2d<f32>;
@group(1) @binding(2) var history_light_in: texture_2d<f32>;
@group(1) @binding(3) var history_visibility_in: texture_2d<f32>;
@group(1) @binding(4) var history_light_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(5) var history_visibility_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6) var resolved_light: texture_storage_2d<rgba16float, write>;
@group(1) @binding(7) var resolved_visibility: texture_storage_2d<rgba16float, write>;

const CLOUD_BLEND: f32 = 0.1;

fn cloud_extent() -> vec2<u32> {
    return (frame.extent + CLOUD_SCALE - 1u) / CLOUD_SCALE;
}

fn cloud_view_direction(cell: vec2<u32>) -> vec3<f32> {
    let pixel = vec2<f32>(cell * CLOUD_SCALE) + f32(CLOUD_SCALE) * 0.5;
    let ndc = pixel / vec2<f32>(frame.extent) * 2.0 - 1.0;
    return camera_ray(vec2<f32>(ndc.x, -ndc.y)).direction;
}

struct PreviousCell {
    valid: bool,
    cell: vec2<f32>,
}

fn previous_cell(direction: vec3<f32>) -> PreviousCell {
    var result = PreviousCell(false, vec2<f32>(0.0));
    if (frame.orthographic != 0u) {
        return result;
    }
    let clip = frame.prev_view_projection * vec4<f32>(direction, 0.0);
    if (clip.w <= 1e-6) {
        return result;
    }
    let ndc = clip.xy / clip.w;
    if (any(abs(ndc) > vec2<f32>(1.0))) {
        return result;
    }
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    result.valid = true;
    result.cell = uv * vec2<f32>(frame.extent) / f32(CLOUD_SCALE) - 0.5;
    return result;
}

struct HistorySample {
    light: vec4<f32>,
    visibility: vec4<f32>,
}

fn sample_history(cell: vec2<f32>) -> HistorySample {
    let last = vec2<i32>(cloud_extent()) - 1;
    let base = vec2<i32>(floor(cell));
    let f = cell - vec2<f32>(base);
    var taps = array<vec2<i32>, 4>(base, base + vec2<i32>(1, 0), base + vec2<i32>(0, 1), base + vec2<i32>(1, 1));
    var weights = array<f32, 4>((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
    var result = HistorySample(vec4<f32>(0.0), vec4<f32>(0.0));
    for (var i = 0u; i < 4u; i++) {
        let tap = clamp(taps[i], vec2<i32>(0), last);
        result.light += textureLoad(history_light_in, tap, 0) * weights[i];
        result.visibility += textureLoad(history_visibility_in, tap, 0) * weights[i];
    }
    return result;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let cell = vec2<i32>(thread_id.xy);
    let last = vec2<i32>(cloud_extent()) - 1;
    if (any(cell > last)) {
        return;
    }
    let light = textureLoad(current_light, cell, 0);
    let visibility = textureLoad(current_visibility, cell, 0);
    var light_min = light;
    var light_max = light;
    var visibility_min = visibility;
    var visibility_max = visibility;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = clamp(cell + vec2<i32>(x, y), vec2<i32>(0), last);
            let tap_light = textureLoad(current_light, tap, 0);
            let tap_visibility = textureLoad(current_visibility, tap, 0);
            light_min = min(light_min, tap_light);
            light_max = max(light_max, tap_light);
            visibility_min = min(visibility_min, tap_visibility);
            visibility_max = max(visibility_max, tap_visibility);
        }
    }
    var out_light = light;
    var out_visibility = visibility;
    let direction = cloud_view_direction(vec2<u32>(cell));
    let cloud_km = visibility_max.a;
    var moved = direction;
    if (cloud_km > 0.0) {
        moved = direction * cloud_km - frame.cloud_motion * 0.001;
    }
    let previous = previous_cell(normalize(moved));
    if (frame.cloud_history_valid != 0u && previous.valid) {
        let history = sample_history(previous.cell);
        let history_light = clamp(history.light, light_min, light_max);
        let history_visibility = clamp(history.visibility, visibility_min, visibility_max);
        out_light = mix(history_light, light, CLOUD_BLEND);
        out_visibility = mix(history_visibility, visibility, CLOUD_BLEND);
    }
    textureStore(history_light_out, cell, out_light);
    textureStore(history_visibility_out, cell, out_visibility);
    textureStore(resolved_light, cell, out_light);
    textureStore(resolved_visibility, cell, out_visibility);
}
