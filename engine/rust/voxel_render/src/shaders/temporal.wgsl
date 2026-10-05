// Temporal accumulation of the noisy visibility, with history reprojected
// through each grid's previous transform. Needs frame.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2) var visibility_noisy: texture_2d<f32>;
@group(1) @binding(3) var history_visibility_in: texture_2d<f32>;
@group(1) @binding(4) var history_meta_in: texture_2d<u32>;
@group(1) @binding(5) var history_visibility_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6) var history_meta_out: texture_storage_2d<rgba32uint, write>;
@group(1) @binding(7) var filter_out: texture_storage_2d<rgba16float, write>;

const CLAMP_SIGMA: f32 = 2.5;
const CLAMP_FLOOR: f32 = 0.02;
const ANTI_LAG_STRENGTH: f32 = 2.0;
const FAST_HISTORY_LIMIT: f32 = 2.0;
const FAST_BLEND_NOISE: f32 = 1.0 / (2.0 * FAST_HISTORY_LIMIT - 1.0);
const UNIFORM_RANGE: f32 = 0.01;
const DISAGREEMENT: f32 = 0.75;
const MOMENT_RADIUS: i32 = 1;
const TAP_WEIGHT_FLOOR: f32 = 1e-2;

struct History {
    mean: vec3<f32>,
    fast: vec3<f32>,
    count: f32,
}

// Whether `tap` lies inside the half resolution visibility grid.
fn in_visibility_extent(tap: vec2<i32>) -> bool {
    return all(tap >= vec2<i32>(0)) && all(vec2<u32>(tap) < visibility_extent());
}

// Whether the history at `tap` belongs to `surface` at the expected view distance.
fn tap_valid(tap: vec2<i32>, surface: u32, expected_distance: f32) -> bool {
    if (!in_visibility_extent(tap)) {
        return false;
    }
    let stored = textureLoad(history_meta_in, tap, 0);
    if (bitcast<f32>(stored.y) <= 0.0 || stored.z != surface) {
        return false;
    }
    let previous_distance = bitcast<f32>(stored.x);
    let tolerance = 0.02 * expected_distance + 0.5 * frame.voxel_size;
    return abs(previous_distance - expected_distance) < tolerance;
}

// The fast history from the visibility alpha and the two packed halves.
fn fast_of(visibility: vec4<f32>, packed: u32) -> vec3<f32> {
    let halves = unpack2x16float(packed);
    return vec3<f32>(visibility.w, halves.x, halves.y);
}

// The long and fast histories and sample count at the previous position of a surface point.
fn reproject(position: vec3<f32>, surface: u32) -> History {
    var history: History;
    history.mean = vec3<f32>(0.0);
    history.fast = vec3<f32>(0.0);
    history.count = 0.0;
    let previous = previous_position(position, surface);
    let clip = frame.prev_view_projection * vec4<f32>(previous, 1.0);
    if (clip.w <= 0.0) {
        return history;
    }
    let expected_distance = length(previous - frame.prev_camera_position);
    let ndc = clip.xy / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let prev_px = (uv * vec2<f32>(frame.extent) - 0.5) * 0.5;
    let base = vec2<i32>(floor(prev_px));
    let f = fract(prev_px);
    var weights = array<f32, 4>(
        (1.0 - f.x) * (1.0 - f.y) + TAP_WEIGHT_FLOOR,
        f.x * (1.0 - f.y) + TAP_WEIGHT_FLOOR,
        (1.0 - f.x) * f.y + TAP_WEIGHT_FLOOR,
        f.x * f.y + TAP_WEIGHT_FLOOR,
    );
    var offsets = array<vec2<i32>, 4>(vec2<i32>(0, 0), vec2<i32>(1, 0), vec2<i32>(0, 1), vec2<i32>(1, 1));
    var weight_sum = 0.0;
    var count = 1e6;
    for (var i = 0; i < 4; i++) {
        let tap = base + offsets[i];
        if (!tap_valid(tap, surface, expected_distance)) {
            continue;
        }
        let visibility = textureLoad(history_visibility_in, tap, 0);
        let stored = textureLoad(history_meta_in, tap, 0);
        history.mean += visibility.xyz * weights[i];
        history.fast += fast_of(visibility, stored.w) * weights[i];
        weight_sum += weights[i];
        count = min(count, bitcast<f32>(stored.y));
    }
    if (weight_sum <= 0.0) {
        return history;
    }
    history.mean /= weight_sum;
    history.fast /= weight_sum;
    history.count = count;
    return history;
}

// Blends one half resolution pixel's noisy visibility into its clamped history.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= visibility_extent())) {
        return;
    }
    let gpx = representative_pixel(px);
    let position = textureLoad(gbuffer_position, gpx, 0);
    let noisy = textureLoad(visibility_noisy, px, 0).xyz;
    if (position.w <= 0.0) {
        textureStore(history_visibility_out, px, vec4<f32>(noisy, 0.0));
        textureStore(history_meta_out, px, vec4<u32>(0u));
        textureStore(filter_out, px, vec4<f32>(noisy, 1.0));
        return;
    }
    let surface = textureLoad(gbuffer_surface, gpx, 0).x;
    let history = reproject(position.xyz, surface);

    var mean = noisy;
    var fast = noisy;
    var count = 1.0;
    if (history.count > 0.0) {
        var low = vec3<f32>(1.0);
        var high = vec3<f32>(0.0);
        var sum = vec3<f32>(0.0);
        var taps = 0.0;
        for (var y = -MOMENT_RADIUS; y <= MOMENT_RADIUS; y++) {
            for (var x = -MOMENT_RADIUS; x <= MOMENT_RADIUS; x++) {
                let tap = px + vec2<i32>(x, y);
                if (!in_visibility_extent(tap)) {
                    continue;
                }
                let tap_pixel = representative_pixel(tap);
                if (textureLoad(gbuffer_surface, tap_pixel, 0).x != surface
                    || textureLoad(gbuffer_position, tap_pixel, 0).w <= 0.0) {
                    continue;
                }
                let value = textureLoad(visibility_noisy, tap, 0).xyz;
                low = min(low, value);
                high = max(high, value);
                sum += value;
                taps += 1.0;
            }
        }
        let spatial_mean = sum / taps;

        fast = mix(history.fast, spatial_mean, 1.0 / min(history.count + 1.0, FAST_HISTORY_LIMIT));
        let deviation = sqrt(saturate(fast * (1.0 - fast)) * FAST_BLEND_NOISE / taps) + CLAMP_FLOOR;
        var clamped = clamp(history.mean, fast - CLAMP_SIGMA * deviation, fast + CLAMP_SIGMA * deviation);
        let overturned = ((high - low) < vec3<f32>(UNIFORM_RANGE)) & (abs(clamped - spatial_mean) > vec3<f32>(DISAGREEMENT));
        clamped = select(clamped, spatial_mean, overturned);
        fast = select(fast, spatial_mean, overturned);
        let excess = abs(history.mean - clamped) / deviation;
        let lag = max(max(excess.x, excess.y), excess.z);

        count = min(history.count * exp(-ANTI_LAG_STRENGTH * lag * lag) + 1.0, f32(max(frame.history_limit, 1u)));
        mean = mix(clamped, noisy, 1.0 / count);
    }
    textureStore(history_visibility_out, px, vec4<f32>(mean, fast.x));
    textureStore(history_meta_out, px, vec4<u32>(
        bitcast<u32>(position.w), bitcast<u32>(count), surface, pack2x16float(fast.yz)));
    textureStore(filter_out, px, vec4<f32>(mean, 1.0 / count));
}
