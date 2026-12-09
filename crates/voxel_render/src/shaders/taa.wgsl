// Temporal anti-aliasing of the HDR colour. The current colour, its
// checkerboard glass already resolved, is fetched where the frame's jitter drew
// each pixel's centre, so every frame offers the same unjittered sample and
// edges hold still. History is fetched bilinearly where the pixel's surface
// was, through its grid's previous pose, and is clamped to the current
// neighbourhood only as far as the pixel has moved lately, so a still image
// keeps its history and distant detail does not flicker. A pixel is
// disoccluded, and its history mostly replaced, only where it and its four
// neighbours are all new in the disocclusion mask. Needs frame.wgsl and
// reproject.wgsl.

@group(1) @binding(0)
var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1)
var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2)
var color_resolved: texture_2d<f32>;
@group(1) @binding(3)
var color_history_in: texture_2d<f32>;
@group(1) @binding(4)
var color_meta_in: texture_2d<u32>;
@group(1) @binding(5)
var color_history_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6)
var color_meta_out: texture_storage_2d<rg32uint, write>;
@group(1) @binding(7)
var particle_light: texture_2d<f32>;
@group(1) @binding(8)
var disocclusion: texture_2d<u32>;

const MOVING_HISTORY_WEIGHT: f32 = 0.5;
const DISOCCLUDED_HISTORY_WEIGHT: f32 = 0.1;
const MAX_VELOCITY_AT_1080P: f32 = 30.0;
const VELOCITY_DECAY: f32 = 0.1;

// The share of the new sample a pixel takes, against a moving one's, once it
// has stood still for as long as its velocity takes to decay: half, so that
// the bright edge of a sign or a far window, which the jitter catches
// differently every frame, stops glittering. A change of the light still
// comes through at once, by the clamp that sets in where the ranges of the
// frame and the history stop overlapping.
const STILL_NEW_SHARE: f32 = 0.5;
const CROSS: array<vec2<i32>, 4> = array<vec2<i32>, 4>(
        vec2<i32>(-1, 0),
        vec2<i32>(1, 0),
        vec2<i32>(0, -1),
        vec2<i32>(0, 1),
    );

// Loads the four by four texels of `source` around the texel `base` into
// `block`, row by row from the texel up and left of it: what a bilinear fetch
// between `base` and the texel after it reads, the same fetch one pixel to
// each side of it and a Catmull-Rom fetch there, so that all of them cost
// sixteen loads between them. Without `corners` the four corner texels,
// which only the Catmull-Rom fetch reads, are left out.
fn load_block(
    source: texture_2d<f32>,
    base: vec2<i32>,
    corners: bool,
    block: ptr<function, array<vec3<f32>, 16>>,
) {
    for(var y = 0; y < 4; y++) {
        for(var x = 0; x < 4; x++) {
            if !corners && (x == 0 || x == 3) && (y == 0 || y == 3) {
                continue;
            }
            (*block)[y * 4 + x] = textureLoad(source, clamped(base + vec2<i32>(x - 1, y - 1)), 0).rgb;
        }
    }
}

// The colour of a block bilinearly sampled `fraction` of the way from its
// texel `cell` to the texels after it.
fn bilinear_in(
    block: ptr<function, array<vec3<f32>, 16>>,
    cell: vec2<i32>,
    fraction: vec2<f32>,
) -> vec3<f32> {
    let first = cell.y * 4 + cell.x;
    let a = (*block)[first];
    let b = (*block)[first + 1];
    let c = (*block)[first + 4];
    let d = (*block)[first + 5];
    return mix(mix(a, b, fraction.x), mix(c, d, fraction.x), fraction.y);
}

// The four Catmull-Rom weights of the texels around a position `fraction` of
// the way from the second to the third.
fn sharp_weights(fraction: f32) -> vec4<f32> {
    let f2 = fraction * fraction;
    let f3 = f2 * fraction;
    return vec4<f32>(
            -0.5 * f3 + f2 - 0.5 * fraction,
            1.5 * f3 - 2.5 * f2 + 1.0,
            -1.5 * f3 + 2.0 * f2 + 0.5 * fraction,
            0.5 * f3 - 0.5 * f2,
        );
}

// The colour of a block `fraction` of the way from its second texel across
// and down to its third, sampled with a Catmull-Rom filter over its sixteen
// texels and kept within the range of the four around the position. A
// bilinear fetch softens the image a little every frame it moves, until thin
// things fade into what surrounds them; this one keeps them, and its range
// keeps it from ringing.
fn sharp_in(block: ptr<function, array<vec3<f32>, 16>>, fraction: vec2<f32>) -> vec3<f32> {
    let across = sharp_weights(fraction.x);
    let down = sharp_weights(fraction.y);
    var sum = vec3<f32>(0.0);
    var low = vec3<f32>(1e30);
    var high = vec3<f32>(-1e30);
    for(var y = 0; y < 4; y++) {
        for(var x = 0; x < 4; x++) {
            let texel = (*block)[y * 4 + x];
            sum += texel * (across[x] * down[y]);
            if x >= 1 && x <= 2 && y >= 1 && y <= 2 {
                low = min(low, texel);
                high = max(high, texel);
            }
        }
    }
    return clamp(sum, low, high);
}

// Whether `px` and its four neighbours are all new, so that a feature thinner
// than a pixel, which the jitter hits only on some frames, keeps its history.
fn disoccluded(px: vec2<i32>) -> bool {
    if textureLoad(disocclusion, px, 0).x == 0u {
        return false;
    }
    for(var index = 0; index < 4; index++) {
        if textureLoad(disocclusion, clamped(px + CROSS[index]), 0).x == 0u {
            return false;
        }
    }
    return true;
}

// The share of the history to keep where particles or glass make the current sample more trustworthy than the reprojected one.
fn reactive_at(px: vec2<i32>) -> f32 {
    if frame.particles_enabled == 0u {
        return 0.0;
    }
    let particle = textureLoad(particle_light, px, 0);
    return max(
            saturate(1.0 - particle.a),
            saturate(max(max(particle.r, particle.g), particle.b) * 0.1),
        );
}

// Blends the resolved current colour with its reprojected, variably clamped history.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if any(thread_id.xy >= frame.extent) {
        return;
    }
    let position = textureLoad(gbuffer_position, px, 0);
    let surface = surface_of(px);
    let stored_distance = bitcast<u32>(select(1.0, position.w, position.w > 0.0));
    textureStore(color_meta_out, px, vec4<u32>(stored_distance, surface, 0u, 0u));
    let unjittered = vec2<f32>(px) + jitter_pixels(frame.jitter);
    var seen: array<vec3<f32>, 16>;
    load_block(color_resolved, vec2<i32>(floor(unjittered)), false, &seen);
    let offset = fract(unjittered);
    let current = bilinear_in(&seen, vec2<i32>(1), offset);
    if frame.taa_enabled == 0u || frame.frame_index == 0u || frame.history_limit <= 1u {
        textureStore(color_history_out, px, vec4<f32>(current, 0.0));
        return;
    }
    var low = current;
    var high = current;
    for(var index = 0; index < 4; index++) {
        let neighbour = bilinear_in(&seen, vec2<i32>(1) + CROSS[index], offset);
        low = min(low, neighbour);
        high = max(high, neighbour);
    }
    let reprojection = reproject(px);
    let previous_pixel = reprojection.pixel;
    if !reprojection.inside {
        textureStore(color_history_out, px, vec4<f32>(current, 1.0));
        return;
    }
    let velocity = length(vec2<f32>(px) - previous_pixel);
    let accumulated = max(
            textureLoad(color_history_in, px, 0).a - VELOCITY_DECAY,
            saturate(velocity),
        );
    var kept: array<vec3<f32>, 16>;
    load_block(color_history_in, vec2<i32>(floor(previous_pixel)), true, &kept);
    let previous_offset = fract(previous_pixel);
    var old = sharp_in(&kept, previous_offset);
    var old_low = old;
    var old_high = old;
    for(var index = 0; index < 4; index++) {
        let neighbour = bilinear_in(&kept, vec2<i32>(1) + CROSS[index], previous_offset);
        old_low = min(old_low, neighbour);
        old_high = max(old_high, neighbour);
    }
    let sum = vec3<f32>(1.0);
    var clamping = accumulated;
    clamping = max(clamping, dot(low, sum) / (dot(old_high, sum) + 0.001) - 0.5);
    clamping = max(clamping, dot(old_low, sum) / (dot(high, sum) + 0.001) - 0.5);
    old = mix(old, clamp(old, low, high), saturate(clamping));
    old = max(old, vec3<f32>(0.0));
    var history_weight = DISOCCLUDED_HISTORY_WEIGHT;
    if !disoccluded(px) {
        let max_velocity = MAX_VELOCITY_AT_1080P * f32(frame.extent.x) / 1920.0;
        history_weight = mix(
                frame.taa_history_weight,
                MOVING_HISTORY_WEIGHT,
                min(velocity, max_velocity) / max_velocity,
            );
        if accumulated <= 0.0 {
            history_weight = 1.0 - (1.0 - history_weight) * STILL_NEW_SHARE;
        }
    }
    let water = textureLoad(color_resolved, clamp(px, vec2<i32>(0), vec2<i32>(frame.extent) - 1), 0)
            .a;
    history_weight *= 1.0 - max(reactive_at(px), water);
    textureStore(color_history_out, px, vec4<f32>(mix(current, old, history_weight), accumulated));
}
