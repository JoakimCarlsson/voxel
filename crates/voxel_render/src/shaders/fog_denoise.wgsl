// Smooths the light the fog scatters: each half resolution pixel takes the
// mean of the pixels on a spiral around it whose rays reach about as far, and
// most of what the same place held a frame ago: fog has no edges of its own,
// and one point a ray leaves a grain a short history does not take out. The reach of the ray is kept
// beside the light, for the next frame and for the composite to tell the fog
// in front of a wall from the fog past its edge. Needs frame.wgsl,
// noise.wgsl and fog.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2) var fog_noisy: texture_2d<f32>;
@group(1) @binding(3) var fog_history_in: texture_2d<f32>;
@group(1) @binding(4) var fog_history_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(5) var fog_filtered: texture_storage_2d<rgba16float, write>;

const FOG_SPIRAL_TAPS: i32 = 16;
const FOG_SPIRAL_RADIUS: f32 = 6.0;
const FOG_GOLDEN_ANGLE: f32 = 2.39996323;

// How far apart the reaches of two rays may lie, as a share of the nearer
// reach, before they stop sharing their fog.
const FOG_REACH_TOLERANCE: f32 = 0.1;

// The share of the history a pixel keeps.
const FOG_HISTORY_SHARE: f32 = 0.88;

// How far away the sky is taken to be when its fog is looked up in the last frame.
const FOG_SKY_DISTANCE: f32 = 1000.0;

// How much a ray that reaches `other` shares its fog with one that reaches `reach`.
fn reach_weight(reach: f32, other: f32) -> f32 {
    return 1.0 - smoothstep(0.0, FOG_REACH_TOLERANCE * reach, abs(other - reach));
}

// The fog the place seen through `px` held a frame ago, weighed over the four
// pixels around where it was then by how alike their reach is; the fourth
// component is zero when none of them is.
fn fog_history(px: vec2<i32>, reach: f32) -> vec4<f32> {
    let position = textureLoad(gbuffer_position, px, 0);
    var point = position.xyz;
    if (position.w <= 0.0) {
        let ray = pixel_ray(px);
        point = ray.origin + ray.direction * min(reach, FOG_SKY_DISTANCE);
    } else {
        point = previous_position(position.xyz, textureLoad(gbuffer_surface, px, 0).x);
    }
    let clip = frame.prev_view_projection * vec4<f32>(point, 1.0);
    if (clip.w <= 0.0) {
        return vec4<f32>(0.0);
    }
    let ndc = clip.xy / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let previous = (uv * vec2<f32>(frame.extent) - 0.5) * 0.5;
    let base = vec2<i32>(floor(previous));
    let f = fract(previous);
    let last = vec2<i32>(visibility_extent()) - 1;
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var index = 0; index < 4; index++) {
        let corner = vec2<i32>(index & 1, index >> 1);
        let tap = base + corner;
        if (any(tap < vec2<i32>(0)) || any(tap > last)) {
            continue;
        }
        let stored = textureLoad(fog_history_in, tap, 0);
        let side = select(1.0 - f, f, corner == vec2<i32>(1));
        let weight = side.x * side.y * reach_weight(reach, stored.a);
        sum += stored.rgb * weight;
        total += weight;
    }
    if (total <= 1e-4) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(sum / total, 1.0);
}

// Smooths the fog of one half resolution pixel and keeps it for the next frame.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    if (any(thread_id.xy >= visibility_extent())) {
        return;
    }
    let vpx = vec2<i32>(thread_id.xy);
    let last = vec2<i32>(visibility_extent()) - 1;
    let own = textureLoad(fog_noisy, vpx, 0);
    let reach = own.a;
    var sum = own.rgb;
    var total = 1.0;
    let start = rand2(thread_id.xy, 613u).x * 6.2831853;
    for (var index = 0; index < FOG_SPIRAL_TAPS; index++) {
        let radius = FOG_SPIRAL_RADIUS * (f32(index) + 1.0) / f32(FOG_SPIRAL_TAPS);
        let turn = start + f32(index) * FOG_GOLDEN_ANGLE;
        let tap = vpx + vec2<i32>(round(vec2<f32>(cos(turn), sin(turn)) * max(radius, 1.0)));
        if (any(tap < vec2<i32>(0)) || any(tap > last)) {
            continue;
        }
        let light = textureLoad(fog_noisy, tap, 0);
        let weight = reach_weight(reach, light.a);
        sum += light.rgb * weight;
        total += weight;
    }
    var fog = sum / total;
    if (frame.fog_history_valid != 0u) {
        let px = fog_pixel(vpx);
        let history = fog_history(px, reach);
        fog = mix(fog, history.rgb, FOG_HISTORY_SHARE * history.a);
    }
    textureStore(fog_history_out, vpx, vec4<f32>(fog, reach));
    textureStore(fog_filtered, vpx, vec4<f32>(fog, reach));
}
