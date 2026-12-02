// Smooths the traced light of the half resolution pixels: each takes the mean
// of the pixels of its own surface on a spiral around it, then half of what
// the same point of the surface held a frame ago, pulled into the range the
// spiral found. The history is short on purpose: a shadow follows what casts
// it within a few frames, and what grain is left the antialiasing takes out.
// The direct light is gathered from half as far as the ambient light, whose
// rays are few and whose shade is soft anyway, so the edge of a shadow stays
// an edge. Needs frame.wgsl and noise.wgsl.

@group(1) @binding(0)
var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1)
var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2)
var light_noisy: texture_2d<f32>;
@group(1) @binding(3)
var history_light_in: texture_2d<f32>;
@group(1) @binding(4)
var history_meta_in: texture_2d<u32>;
@group(1) @binding(5)
var history_light_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6)
var history_meta_out: texture_storage_2d<rgba32uint, write>;
@group(1) @binding(7)
var light_filtered: texture_storage_2d<rgba16float, write>;

const SPIRAL_TAPS: i32 = 16;
const SPIRAL_FIRST_RADIUS: f32 = 2.0;
const SPIRAL_LAST_RADIUS: f32 = 12.0;
const SPIRAL_RAMP: f32 = 1.2;
const DIRECT_RADIUS_SCALE: f32 = 0.75;
const GOLDEN_ANGLE: f32 = 2.39996323;

// The share of the history a still pixel keeps of its direct light, the share
// one keeps that moves FAST_PIXELS_AT_1080P pixels a frame or more, and that
// speed. The direct light follows what casts its shadows within a few frames.
const HISTORY_SHARE: f32 = 0.9;
const FAST_HISTORY_SHARE: f32 = 0.1;
const FAST_PIXELS_AT_1080P: f32 = 30.0;

// How many standard deviations of the direct light the spiral finds around
// its mean a pixel's history may lie and still be kept: a box that follows
// the spread of the taps rather than their extremes, which one noisy tap
// would widen until it held any history.
const DIRECT_CLAMP_DEVIATIONS: f32 = 1.25;

// The share of the history the ambient light keeps at most once what the
// spiral finds differs from it by more than a frame's noise.
const SURPRISED_AMBIENT_SHARE: f32 = 0.8;

// The same shares for the ambient light, which a few rays over a hemisphere
// make far noisier than one ray toward a light, and which stays what it was
// on its surface however the camera moves: it is kept long, so that a single
// frame is already clean where the antialiasing has no history to hide
// behind, as on everything that moves across the screen.
const AMBIENT_HISTORY_SHARE: f32 = 0.98;
const FAST_AMBIENT_HISTORY_SHARE: f32 = 0.93;

const TAP_WEIGHT_FLOOR: f32 = 1e-2;

// The summed weight of the taps that share a pixel's surface from which the
// spiral counts as a full neighbourhood. A pixel with less, as on a face a
// voxel wide, has little to average with and no range worth pulling its
// history into, so it trusts its history instead: it keeps
// LONE_HISTORY_SHARE of it, unclamped, in proportion to what is missing.
const FULL_NEIGHBOURHOOD: f32 = 5.0;
const LONE_HISTORY_SHARE: f32 = 0.98;

// How far the ambient share the spiral finds this frame may lie from what the
// history holds before the history is given up, and the span over which it
// is: a wall blown away or a door opened changes the shade around it by more
// than a frame's noise does, and the shade then follows within a few frames
// instead of a second.
const AMBIENT_SURPRISE_FLOOR: f32 = 0.2;
const AMBIENT_SURPRISE_SPAN: f32 = 0.25;

// The shares of the history of its plane a pixel without history takes.
const NEARBY_DIRECT_SHARE: f32 = 0.5;
const NEARBY_AMBIENT_SHARE: f32 = 0.9;

struct Gathered {
    mean: vec4<f32>,
    low: vec4<f32>,
    high: vec4<f32>,
    company: vec4<f32>,
}

struct History {
    valid: bool,
    light: vec4<f32>,
    speed: f32,
    base: vec2<i32>,
    distance: f32,
    on_screen: bool,
}

// Whether `tap` lies inside the half resolution grid.
fn in_light_extent(tap: vec2<i32>) -> bool {
    return all(tap >= vec2<i32>(0)) && all(vec2<u32>(tap) < visibility_extent());
}

// How far from the plane of a pixel, in voxels, a tap that lies the same way
// may be and still share its light. The direct light keeps to the plane, so
// that a lit curtain does not glow onto the wall around its window; the
// ambient share reaches three voxels, from a sill or a moulding to the wall
// it stands out of and over the steps of a round pipe, since such faces are
// too narrow to find enough of their own and would be left blotchy.
const DIRECT_PLANE_REACH: f32 = 0.5;
const AMBIENT_PLANE_REACH: f32 = 3.0;

// Whether the pixel `tap` lies the same way as the surface of a pixel at
// `position` with world normal `normal`, within `reach` voxels of its plane.
fn shares_light(
    tap: vec2<i32>,
    surface: u32,
    normal: vec3<f32>,
    position: vec3<f32>,
    reach: f32,
) -> bool {
    if !in_light_extent(tap) {
        return false;
    }
    let tap_pixel = representative_pixel(tap);
    let tap_position = textureLoad(gbuffer_position, tap_pixel, 0);
    if tap_position.w <= 0.0 {
        return false;
    }
    let tap_surface = textureLoad(gbuffer_surface, tap_pixel, 0).x;
    return surfaces_aligned(surface, normal, tap_surface)
        && abs(dot(tap_position.xyz - position, normal)) < reach * frame.voxel_size;
}

// The mean of the light around `px` on a spiral that starts at `angle`, over
// the pixels that share its surface, each counting for less the further out
// it lies, and the range the pixel's history may be pulled into: for the
// ambient share in `a` what the taps would turn the pixel's own light into by
// their weight, for the direct light in `rgb` DIRECT_CLAMP_DEVIATIONS around
// the mean. The direct light is gathered at DIRECT_RADIUS_SCALE of the radius
// the ambient share is.
fn gathered(
    px: vec2<i32>,
    surface: u32,
    normal: vec3<f32>,
    position: vec3<f32>,
    angle: f32,
) -> Gathered {
    let own = textureLoad(light_noisy, px, 0);
    var sum = own;
    var total = vec4<f32>(1.0);
    var low = own;
    var high = own;
    var squares = own.rgb * own.rgb;
    for(var index = 0; index < SPIRAL_TAPS; index++) {
        let radius = mix(
                SPIRAL_FIRST_RADIUS,
                SPIRAL_LAST_RADIUS,
                f32(index) / f32(SPIRAL_TAPS - 1),
            );
        let turn = angle + f32(index) * GOLDEN_ANGLE;
        let offset = vec2<f32>(cos(turn), sin(turn)) * radius;
        let weight = SPIRAL_RAMP - radius / SPIRAL_LAST_RADIUS;
        let far_tap = px + vec2<i32>(round(offset));
        if shares_light(far_tap, surface, normal, position, AMBIENT_PLANE_REACH) {
            let light = textureLoad(light_noisy, far_tap, 0);
            let mixed = mix(own.a, light.a, saturate(weight));
            low.a = min(low.a, mixed);
            high.a = max(high.a, mixed);
            sum.a += light.a * weight;
            total.a += weight;
        }
        let near_tap = px + vec2<i32>(round(offset * DIRECT_RADIUS_SCALE));
        if shares_light(near_tap, surface, normal, position, DIRECT_PLANE_REACH) {
            let light = textureLoad(light_noisy, near_tap, 0);
            sum += vec4<f32>(light.rgb * weight, 0.0);
            squares += light.rgb * light.rgb * weight;
            total += vec4<f32>(vec3<f32>(weight), 0.0);
        }
    }
    let mean = sum / total;
    let deviation = sqrt(max(squares / total.rgb - mean.rgb * mean.rgb, vec3<f32>(0.0)));
    let reach = deviation * DIRECT_CLAMP_DEVIATIONS;
    low = vec4<f32>(max(mean.rgb - reach, vec3<f32>(0.0)), low.a);
    high = vec4<f32>(mean.rgb + reach, high.a);
    return Gathered(mean, low, high, saturate((total - 1.0) / FULL_NEIGHBOURHOOD));
}

// How many voxels along its face normal the point `position` of `surface`
// lies from the origin of its grid: the same for every point of one plane of
// the grid, wherever the grid moves.
fn surface_layer(position: vec3<f32>, surface: u32) -> f32 {
    let rec = grids[surface_grid(surface)];
    let local = world_to_grid(rec, position - rec.origin) / frame.voxel_size;
    return dot(local, face_normal(surface_face(surface)));
}

// Whether the history at `tap` belongs to the plane of `surface`, which lies
// `layer` voxels into its grid: the same face of the same grid in the same
// layer, so that a pipe does not take over the light of the wall a hand
// behind it. For a surface of another grid that lies the same way, as the
// fragments of a broken wall do, the view distance has to be the expected.
fn history_valid(
    tap: vec2<i32>,
    surface: u32,
    normal: vec3<f32>,
    layer: f32,
    expected_distance: f32,
) -> bool {
    if !in_light_extent(tap) {
        return false;
    }
    let stored = textureLoad(history_meta_in, tap, 0);
    if stored.y == 0u || !surfaces_aligned(surface, normal, stored.z) {
        return false;
    }
    if surface_grid(stored.z) == surface_grid(surface) {
        return abs(bitcast<f32>(stored.w) - layer) < 0.5;
    }
    let previous_distance = bitcast<f32>(stored.x);
    let tolerance = 0.02 * expected_distance + 0.5 * frame.voxel_size;
    return abs(previous_distance - expected_distance) < tolerance;
}

// The light a surface point held a frame ago, from the pixels around where it
// was then that show the same surface, and how many pixels of the full image
// it has moved since; not valid when none of them does.
fn history_of(
    px: vec2<i32>,
    position: vec3<f32>,
    surface: u32,
    normal: vec3<f32>,
    layer: f32,
) -> History {
    var history = History(false, vec4<f32>(0.0), 0.0, vec2<i32>(0), 0.0, false);
    let previous = previous_position(position, surface);
    let clip = frame.prev_view_projection * vec4<f32>(previous, 1.0);
    if clip.w <= 0.0 {
        return history;
    }
    let expected_distance = length(previous - frame.prev_camera_position);
    let ndc = clip.xy / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let full_px = uv * vec2<f32>(frame.extent) - 0.5;
    history.speed = length(full_px - vec2<f32>(representative_pixel(px)));
    let prev_px = full_px * 0.5;
    history.base = vec2<i32>(round(prev_px));
    history.distance = expected_distance;
    history.on_screen = true;
    let base = vec2<i32>(floor(prev_px));
    let f = fract(prev_px);
    var weights = array<f32, 4>(
            (1.0 - f.x) * (1.0 - f.y) + TAP_WEIGHT_FLOOR,
            f.x * (1.0 - f.y) + TAP_WEIGHT_FLOOR,
            (1.0 - f.x) * f.y + TAP_WEIGHT_FLOOR,
            f.x * f.y + TAP_WEIGHT_FLOOR,
        );
    var offsets = array<vec2<i32>, 4>(
            vec2<i32>(0, 0),
            vec2<i32>(1, 0),
            vec2<i32>(0, 1),
            vec2<i32>(1, 1),
        );
    var weight_sum = 0.0;
    for(var i = 0; i < 4; i++) {
        let tap = base + offsets[i];
        if !history_valid(tap, surface, normal, layer, expected_distance) {
            continue;
        }
        history.light += textureLoad(history_light_in, tap, 0) * weights[i];
        weight_sum += weights[i];
    }
    if weight_sum <= 0.0 {
        return history;
    }
    history.light /= weight_sum;
    history.valid = true;
    return history;
}

// The history of the plane of a pixel that has none of its own, as a strip
// of wall that comes into view between the bars of a railing: the mean of
// what the pixels two, four and six steps to each side of where it would
// have been hold of its plane, and in the fourth component of the second
// value whether any did. Such a pixel would otherwise show one frame's rays
// until its history has grown, every frame anew while the camera moves.
fn history_nearby(
    history: History,
    surface: u32,
    normal: vec3<f32>,
    layer: f32,
) -> array<vec4<f32>, 2> {
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for(var index = 0; index < 12; index++) {
        let reach = 2 * (1 + index / 4);
        let side = index % 4;
        let step = vec2<i32>(
                select(0, select(-reach, reach, side == 0), side < 2),
                select(0, select(-reach, reach, side == 2), side >= 2),
            );
        let tap = history.base + step;
        if !history_valid(tap, surface, normal, layer, history.distance) {
            continue;
        }
        sum += textureLoad(history_light_in, tap, 0);
        total += 1.0;
    }
    if total <= 0.0 {
        return array<vec4<f32>, 2>(vec4<f32>(0.0), vec4<f32>(0.0));
    }
    return array<vec4<f32>, 2>(sum / total, vec4<f32>(0.0, 0.0, 0.0, 1.0));
}

// The history `history` averaged with that of the pixels a step and two
// steps to each side of where the surface point was, as far as they show its
// plane. A face a voxel wide has neighbours along its length that the spiral
// seldom finds; their light, already averaged over many frames, is what
// takes the blotches out of such a face. The light spreads only along the
// plane, and a little further every frame.
fn history_around(history: History, surface: u32, normal: vec3<f32>, layer: f32) -> vec4<f32> {
    var sum = history.light;
    var total = 1.0;
    for(var index = 0; index < 8; index++) {
        let reach = 1 + index / 4;
        let side = index % 4;
        let step = vec2<i32>(
                select(0, select(-reach, reach, side == 0), side < 2),
                select(0, select(-reach, reach, side == 2), side >= 2),
            );
        let tap = history.base + step;
        if !history_valid(tap, surface, normal, layer, history.distance) {
            continue;
        }
        sum += textureLoad(history_light_in, tap, 0);
        total += 1.0;
    }
    return sum / total;
}

// Smooths one half resolution pixel's light and keeps it for the next frame.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if any(thread_id.xy >= visibility_extent()) {
        return;
    }
    let gpx = representative_pixel(px);
    let position = textureLoad(gbuffer_position, gpx, 0);
    if position.w <= 0.0 {
        let light = textureLoad(light_noisy, px, 0);
        textureStore(history_light_out, px, light);
        textureStore(history_meta_out, px, vec4<u32>(0u));
        textureStore(light_filtered, px, light);
        return;
    }
    let surface = textureLoad(gbuffer_surface, gpx, 0).x;
    let normal = surface_normal(surface);
    let angle = rand2(vec2<u32>(px), 977u).x * GOLDEN_ANGLE;
    let spatial = gathered(px, surface, normal, position.xyz, angle);
    var light = spatial.mean;
    let layer = surface_layer(position.xyz, surface);
    let history = history_of(px, position.xyz, surface, normal, layer);
    if history.valid {
        let fast = FAST_PIXELS_AT_1080P * f32(frame.extent.y) / 1080.0;
        let still = 1.0 - saturate(history.speed / fast);
        let steady = vec4<f32>(vec3<f32>(HISTORY_SHARE), AMBIENT_HISTORY_SHARE);
        let hurried = vec4<f32>(vec3<f32>(FAST_HISTORY_SHARE), FAST_AMBIENT_HISTORY_SHARE);
        var share = mix(
                hurried,
                mix(vec4<f32>(LONE_HISTORY_SHARE), steady, spatial.company),
                still,
            );
        let wide = history_around(history, surface, normal, layer);
        let own_share = vec4<f32>(spatial.company.rgb, 0.0);
        let kept = mix(wide, history.light, own_share);
        let surprise = saturate(
                (abs(spatial.mean.a - kept.a) - AMBIENT_SURPRISE_FLOOR) / AMBIENT_SURPRISE_SPAN,
            ) * spatial.company.a;
        share.a = mix(share.a, min(share.a, SURPRISED_AMBIENT_SHARE), surprise);
        let pulled = clamp(kept, spatial.low, spatial.high);
        light = mix(light, mix(kept, pulled, spatial.company), share);
    } else if history.on_screen {
        let nearby = history_nearby(history, surface, normal, layer);
        let share = vec4<f32>(vec3<f32>(NEARBY_DIRECT_SHARE), NEARBY_AMBIENT_SHARE) * nearby[1].a;
        light = mix(light, nearby[0], share);
    }
    textureStore(history_light_out, px, light);
    textureStore(
        history_meta_out,
        px,
        vec4<u32>(bitcast<u32>(position.w), 1u, surface, bitcast<u32>(layer)),
    );
    textureStore(light_filtered, px, light);
}
