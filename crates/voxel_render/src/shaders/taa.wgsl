// Temporal anti-aliasing of the HDR colour. Needs frame.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2) var color_current: texture_2d<f32>;
@group(1) @binding(3) var color_history_in: texture_2d<f32>;
@group(1) @binding(4) var color_meta_in: texture_2d<u32>;
@group(1) @binding(5) var color_history_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6) var color_meta_out: texture_storage_2d<rg32uint, write>;
@group(1) @binding(7) var particle_light: texture_2d<f32>;

const SKY_SURFACE: u32 = 0xffffffffu;
const HISTORY_LIMIT: f32 = 20.0;

struct HistorySample {
    color: vec3<f32>,
    count: f32,
}

// The bilinear history colour and sample count at `pixel` from the taps that match the surface and distance.
fn history_at(pixel: vec2<f32>, surface: u32, expected_distance: f32, edge: bool) -> HistorySample {
    let base = vec2<i32>(floor(pixel));
    let fraction = fract(pixel);
    var sum = vec3<f32>(0.0);
    var weight_sum = 0.0;
    var count = 0.0;
    for (var y = 0; y <= 1; y++) {
        for (var x = 0; x <= 1; x++) {
            let tap = base + vec2<i32>(x, y);
            if (any(tap < vec2<i32>(0)) || any(vec2<u32>(tap) >= frame.extent)) {
                continue;
            }
            let stored = textureLoad(color_meta_in, tap, 0);
            if (stored.x == 0u) {
                continue;
            }
            let same_surface = stored.y == surface;
            if (!same_surface && !edge) {
                continue;
            }
            if (same_surface && surface != SKY_SURFACE) {
                let tolerance = 0.02 * expected_distance + 0.5 * frame.voxel_size;
                if (abs(bitcast<f32>(stored.x) - expected_distance) > tolerance) {
                    continue;
                }
            }
            let weight = select(fraction.x, 1.0 - fraction.x, x == 0) * select(fraction.y, 1.0 - fraction.y, y == 0);
            let history = textureLoad(color_history_in, tap, 0);
            sum += history.rgb * weight;
            weight_sum += weight;
            count += min(history.a, HISTORY_LIMIT) * weight * select(0.25, 1.0, same_surface);
        }
    }
    if (weight_sum <= 0.0) {
        return HistorySample(vec3<f32>(0.0), 0.0);
    }
    return HistorySample(sum / weight_sum, count / weight_sum);
}

// The surface id of the pixel `px`, or the sky surface where nothing was hit.
fn surface_of(px: vec2<i32>) -> u32 {
    if (textureLoad(gbuffer_position, px, 0).w > 0.0) {
        return textureLoad(gbuffer_surface, px, 0).x;
    }
    return SKY_SURFACE;
}

// Blends the current colour with its reprojected, clamped history.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    let position = textureLoad(gbuffer_position, px, 0);
    let surface = surface_of(px);
    let input_color = textureLoad(color_current, px, 0);
    let current = input_color.rgb;
    let stored_distance = bitcast<u32>(select(1.0, position.w, position.w > 0.0));
    if (frame.taa_enabled == 0u) {
        textureStore(color_history_out, px, vec4<f32>(current, 1.0));
        textureStore(color_meta_out, px, vec4<u32>(stored_distance, surface, 0u, 0u));
        return;
    }
    var low = current;
    var high = current;
    var edge = false;
    let last = vec2<i32>(frame.extent) - 1;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = clamp(px + vec2<i32>(x, y), vec2<i32>(0), last);
            edge = edge || surface_of(tap) != surface;
            let color = textureLoad(color_current, tap, 0).rgb;
            low = min(low, color);
            high = max(high, color);
        }
    }
    var result = current;
    var count = 1.0;
    if (frame.frame_index > 0u && frame.history_limit > 1u) {
        var previous: vec3<f32>;
        var expected_distance = 0.0;
        if (surface == SKY_SURFACE) {
            previous = frame.prev_camera_position + pixel_ray(px).direction * 1000.0;
        } else {
            previous = previous_position(position.xyz, surface);
            expected_distance = length(previous - frame.prev_camera_position);
        }
        let clip = frame.prev_view_projection * vec4<f32>(previous, 1.0);
        if (clip.w > 0.0) {
            let ndc = clip.xy / clip.w;
            let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
            let pixel = uv * vec2<f32>(frame.extent) - 0.5;
            if (all(pixel >= vec2<f32>(-0.5)) && all(pixel <= vec2<f32>(frame.extent) - 0.5)) {
                let history = history_at(pixel, surface, expected_distance, edge);
                if (history.count > 0.0) {
                    let clipped = clamp(history.color, low, high);
                    let contrast = length(history.color - clipped) / (length(high - low) + 0.01);
                    var reactive = input_color.a;
                    if (frame.particles_enabled != 0u) {
                        let particle = textureLoad(particle_light, px, 0);
                        reactive = max(reactive, max(saturate(1.0 - particle.a),
                            saturate(max(max(particle.r, particle.g), particle.b) * 0.1)));
                    }
                    let blend = max(
                        max(1.0 - frame.taa_history_weight, 1.0 / min(history.count + 1.0, HISTORY_LIMIT)),
                        max(saturate(contrast), reactive));
                    result = mix(clipped, current, blend);
                    count = min(history.count + 1.0, HISTORY_LIMIT);
                }
            }
        }
    }
    textureStore(color_history_out, px, vec4<f32>(result, count));
    textureStore(color_meta_out, px, vec4<u32>(stored_distance, surface, 0u, 0u));
}
