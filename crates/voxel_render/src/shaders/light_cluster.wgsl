// Finds which lights reach each 8x8 pixel tile of the screen: a tile's lights
// are the bits of its words, set for every light whose range touches the
// stretch of the view rays of the tile from the camera to the furthest
// surface it shows, or as far as the fog reaches where it shows the sky. That
// holds every light that reaches a surface of the tile and every light the
// fog in front of it scatters. Needs frame.wgsl.

@group(0) @binding(9) var<storage, read_write> clusters: array<atomic<u32>>;
@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;

const TILE_THREADS: u32 = 64u;

// Pixels from the middle of a tile to the corner the cone around its rays
// passes through, a little beyond the tile's own corner.
const TILE_CONE_PIXELS: i32 = 5;

// How much wider than measured the cone counts, and the slack in metres on top.
const TILE_CONE_SLACK: f32 = 1.1;
const TILE_CONE_MARGIN: f32 = 0.05;

var<workgroup> tile_far: array<f32, 64>;

@compute @workgroup_size(8, 8, 1)
fn main(
    @builtin(global_invocation_id) thread_id: vec3<u32>,
    @builtin(workgroup_id) group_id: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    var far = 0.0;
    if (all(thread_id.xy < frame.extent)) {
        let distance = textureLoad(gbuffer_position, vec2<i32>(thread_id.xy), 0).w;
        if (distance > 0.0) {
            far = distance;
        } else if (frame.fog_enabled != 0u) {
            far = frame.fog_distance;
        }
    }
    tile_far[local] = far;
    workgroupBarrier();

    for (var stride = TILE_THREADS / 2u; stride > 0u; stride >>= 1u) {
        if (local < stride) {
            tile_far[local] = max(tile_far[local], tile_far[local + stride]);
        }
        workgroupBarrier();
    }

    let tile_index = group_id.y * frame.tile_count_x + group_id.x;
    let base = tile_index * frame.light_words;
    for (var word = local; word < frame.light_words; word += TILE_THREADS) {
        atomicStore(&clusters[base + word], 0u);
    }
    storageBarrier();
    workgroupBarrier();

    let reach = tile_far[0];
    if (reach <= 0.0) {
        return;
    }
    let middle = vec2<i32>(group_id.xy * 8u) + 4;
    let axis = pixel_ray(middle);
    let edge = pixel_ray(middle + TILE_CONE_PIXELS);
    for (var i = local; i < frame.light_count; i += TILE_THREADS) {
        let light = lights[i];
        var touches = true;
        if (light.kind != KIND_DIRECTIONAL) {
            let along = clamp(dot(light.position - axis.origin, axis.direction), 0.0, reach);
            let nearest = axis.origin + axis.direction * along;
            let width = length(edge.origin + edge.direction * along - nearest);
            touches = distance(nearest, light.position)
                <= light.range + width * TILE_CONE_SLACK + TILE_CONE_MARGIN;
        }
        if (touches) {
            atomicOr(&clusters[base + (i >> 5u)], 1u << (i & 31u));
        }
    }
}
