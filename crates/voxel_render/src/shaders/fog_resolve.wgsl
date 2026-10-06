// Spatial resolve of the noisy fog, which keeps no history so a moving camera cannot drag a trail. Needs frame.wgsl and fog.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var fog_noisy: texture_2d<f32>;
@group(1) @binding(2) var fog_history_in: texture_2d<f32>;
@group(1) @binding(3) var fog_history_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(4) var fog_resolved: texture_storage_2d<rgba16float, write>;

const FOG_FILTER_REACH: i32 = 3;
const FOG_FILTER_FALLOFF: f32 = 0.18;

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
    var mean = vec4<f32>(0.0);
    var samples = 0.0;
    let px = min(fog_representative_pixel(vpx), vec2<i32>(frame.extent) - 1);
    let surface = textureLoad(gbuffer_position, px, 0);
    let sky = surface.w <= 0.0;
    let depth = select(min(surface.w, frame.fog_distance), frame.fog_distance, sky);
    for (var y = -FOG_FILTER_REACH; y <= FOG_FILTER_REACH; y++) {
        for (var x = -FOG_FILTER_REACH; x <= FOG_FILTER_REACH; x++) {
            let tap = clamp(vpx + vec2<i32>(x, y), vec2<i32>(0), extent - 1);
            let tap_pixel = min(fog_representative_pixel(tap), vec2<i32>(frame.extent) - 1);
            let tap_distance = textureLoad(gbuffer_position, tap_pixel, 0).w;
            let tap_sky = tap_distance <= 0.0;
            let difference = abs(min(tap_distance, frame.fog_distance) - depth);
            let tolerance = 0.1 * depth + frame.voxel_size;
            if (tap_sky != sky || (!sky && difference > tolerance)) {
                continue;
            }
            let value = textureLoad(fog_noisy, tap, 0);
            let weight = exp(-FOG_FILTER_FALLOFF * f32(x * x + y * y));
            mean += value * weight;
            samples += weight;
        }
    }
    mean /= samples;

    let result = mean;
    textureStore(fog_history_out, vpx, result);
    textureStore(fog_resolved, vpx, result);
}
