// Temporal resolve of the noisy fog. Needs frame.wgsl and fog.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var fog_noisy: texture_2d<f32>;
@group(1) @binding(2) var fog_history_in: texture_2d<f32>;
@group(1) @binding(3) var fog_history_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(4) var fog_resolved: texture_storage_2d<rgba16float, write>;

const FOG_BLEND: f32 = 0.12;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let vpx = vec2<i32>(thread_id.xy);
    let extent = vec2<i32>(fog_extent());
    if (any(vpx >= extent)) {
        return;
    }
    if (frame.fog_enabled == 0u) {
        textureStore(fog_history_out, vpx, vec4<f32>(0.0, 0.0, 0.0, 1.0));
        textureStore(fog_resolved, vpx, vec4<f32>(0.0, 0.0, 0.0, 1.0));
        return;
    }
    var low = vec4<f32>(1e9);
    var high = vec4<f32>(-1e9);
    var mean = vec4<f32>(0.0);
    var samples = 0.0;
    var edge = false;
    let px = min(fog_representative_pixel(vpx), vec2<i32>(frame.extent) - 1);
    let surface = textureLoad(gbuffer_position, px, 0);
    let sky = surface.w <= 0.0;
    let depth = select(min(surface.w, frame.fog_distance), frame.fog_distance, sky);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = clamp(vpx + vec2<i32>(x, y), vec2<i32>(0), extent - 1);
            let tap_pixel = min(fog_representative_pixel(tap), vec2<i32>(frame.extent) - 1);
            let tap_distance = textureLoad(gbuffer_position, tap_pixel, 0).w;
            let tap_sky = tap_distance <= 0.0;
            let difference = abs(min(tap_distance, frame.fog_distance) - depth);
            let tolerance = 0.1 * depth + frame.voxel_size;
            if (tap_sky != sky || (!sky && difference > tolerance)) {
                edge = true;
                continue;
            }
            let value = textureLoad(fog_noisy, tap, 0);
            low = min(low, value);
            high = max(high, value);
            mean += value;
            samples += 1.0;
        }
    }
    mean /= samples;

    let ray = pixel_ray(px);
    let anchor = ray.origin + ray.direction * (depth * 0.5);
    let clip = frame.prev_view_projection * vec4<f32>(anchor, 1.0);
    var result = mean;
    if (!edge && clip.w > 0.0 && frame.frame_index > 0u) {
        let ndc = clip.xy / clip.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        let previous = vec2<i32>(uv * vec2<f32>(extent));
        if (all(previous >= vec2<i32>(0)) && all(previous < extent)) {
            let history = clamp(textureLoad(fog_history_in, previous, 0), low, high);
            result = mix(history, mean, FOG_BLEND);
        }
    }
    textureStore(fog_history_out, vpx, result);
    textureStore(fog_resolved, vpx, result);
}
