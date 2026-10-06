// Finds which lights reach each 8x8 pixel tile of the screen: a tile's lights
// are the bits of its words, set for every light whose range touches the box
// around the tile's visible surfaces. Needs frame.wgsl.

@group(0) @binding(9) var<storage, read_write> clusters: array<atomic<u32>>;
@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;

const TILE_THREADS: u32 = 64u;

var<workgroup> tile_min: array<vec3<f32>, 64>;
var<workgroup> tile_max: array<vec3<f32>, 64>;
var<workgroup> tile_any: array<u32, 64>;

@compute @workgroup_size(8, 8, 1)
fn main(
    @builtin(global_invocation_id) thread_id: vec3<u32>,
    @builtin(workgroup_id) group_id: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    var lo = vec3<f32>(1e30);
    var hi = vec3<f32>(-1e30);
    var any_hit = 0u;
    if (all(thread_id.xy < frame.extent)) {
        let position = textureLoad(gbuffer_position, vec2<i32>(thread_id.xy), 0);
        if (position.w > 0.0) {
            lo = position.xyz;
            hi = position.xyz;
            any_hit = 1u;
        }
    }
    tile_min[local] = lo;
    tile_max[local] = hi;
    tile_any[local] = any_hit;
    workgroupBarrier();

    for (var stride = TILE_THREADS / 2u; stride > 0u; stride >>= 1u) {
        if (local < stride) {
            tile_min[local] = min(tile_min[local], tile_min[local + stride]);
            tile_max[local] = max(tile_max[local], tile_max[local + stride]);
            tile_any[local] |= tile_any[local + stride];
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

    if (tile_any[0] == 0u) {
        return;
    }
    let bounds_min = tile_min[0];
    let bounds_max = tile_max[0];
    for (var i = local; i < frame.light_count; i += TILE_THREADS) {
        let light = lights[i];
        var touches = true;
        if (light.kind != KIND_DIRECTIONAL) {
            let closest = clamp(light.position, bounds_min, bounds_max);
            let delta = light.position - closest;
            touches = dot(delta, delta) <= light.range * light.range;
        }
        if (touches) {
            atomicOr(&clusters[base + (i >> 5u)], 1u << (i & 31u));
        }
    }
}
