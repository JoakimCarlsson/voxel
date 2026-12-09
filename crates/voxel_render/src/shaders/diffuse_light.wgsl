// The light that reaches each surface, traced at half resolution: one ray
// toward every light that reaches it and a few over the hemisphere for the
// ambient light, each either blocked or not, which the denoiser then smooths.
// The colour of the direct light is written with its shadows in it and the
// ambient light as the share of it that arrives, so the composite only has to
// multiply by the surface colour. A light counts along a normal smoothed over
// the faces around the pixel, so the edges of voxels near the camera catch
// the light as if they were rounded. Counts the rays and the volume steps
// they took while a profile is recording. Needs frame.wgsl, trace.wgsl,
// noise.wgsl, lighting.wgsl, light_sample.wgsl and particle_volume.wgsl.

@group(1) @binding(0)
var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1)
var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2)
var light_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(3)
var<storage, read_write> ray_stats: array<atomic<u32>>;

const SMOOTH_TAPS: i32 = 8;
const SMOOTH_RADIUS_AT_1080P: f32 = 3.0;
const SMOOTH_DISTANCE: f32 = 5.0;
const GOLDEN_ANGLE: f32 = 2.39996323;

// How much of the ambient light arrives from straight below, against one from
// straight above: the sky is brighter than the ground under it.
const AMBIENT_FROM_BELOW: f32 = 0.6;

// The brightness of a light on a surface, as the exposure shows it, from which
// it is always traced. A fainter one is traced for the share of the pixels its
// brightness is of this, and counts as much more where it is, so the mean
// stays what it was while a pixel far from a lamp, or under a faint moon,
// seldom traces a ray for it. A light that is traced so adds this brightness
// and no more, however faint it is, which the denoiser takes without leaving
// blotches, and none is cut off at a brightness the eye can tell, so no light
// pops in as it nears or as the lamps come on at dusk.
const FAINT_LIGHT_HIGH: f32 = 0.04;

// The share of the pixels under which a light is not worth a draw.
const FAINT_LIGHT_SHARE: f32 = 1e-3;

// The shadow rays a point in a penumbra traces beyond its first two, and the
// step of the three dimensional R2 sequence that spreads them over the
// extent of the light.
const PENUMBRA_RAYS: u32 = 4u;
const PENUMBRA_STEP: vec3<f32> = vec3<f32>(0.8191725134, 0.6710436067, 0.5497004779);

var<workgroup> group_counts: array<atomic<u32>, 4>;

// Adds `value` to the 64 bit counter at words `low` and `low + 1`.
fn add_wide(low: u32, value: u32) {
    let previous = atomicAdd(&ray_stats[low], value);
    if previous + value < previous {
        atomicAdd(&ray_stats[low + 1u], 1u);
    }
}

// Sums the counts of a workgroup and adds them to the counters: the shadow
// rays, their steps, the ambient rays and their steps.
fn record_ray_stats(counts: vec4<u32>, local: u32) {
    if local < 4u {
        atomicStore(&group_counts[local], 0u);
    }
    workgroupBarrier();
    atomicAdd(&group_counts[0], counts.x);
    atomicAdd(&group_counts[1], counts.y);
    atomicAdd(&group_counts[2], counts.z);
    atomicAdd(&group_counts[3], counts.w);
    workgroupBarrier();
    if local == 0u {
        atomicAdd(&ray_stats[0], atomicLoad(&group_counts[0]));
        add_wide(1u, atomicLoad(&group_counts[1]));
        atomicAdd(&ray_stats[3], atomicLoad(&group_counts[2]));
        add_wide(4u, atomicLoad(&group_counts[3]));
    }
}

// Three numbers in [0, 1) for `pixel` that change every frame.
fn rand3(pixel: vec2<u32>, salt: u32) -> vec3<f32> {
    return vec3<f32>(rand2(pixel, salt), rand2(pixel, salt + 1u).x);
}

// The normal the surface of `px` is lit along: its face normal, turned toward
// the normals of the other faces within a few pixels that lie at the same
// view distance, on a fixed spiral whose taps count for less the further out
// they are. The spiral shrinks with the distance and is gone at
// SMOOTH_DISTANCE metres, where a voxel is too small for its edges to show.
// Glass keeps its face normal, and so does a pixel beside a silhouette, whose
// neighbours lie at another distance.
fn smoothed_normal(
    px: vec2<i32>,
    position: vec4<f32>,
    surface: u32,
    normal: vec3<f32>,
) -> vec3<f32> {
    let size = SMOOTH_RADIUS_AT_1080P * f32(frame.extent.y) / 1080.0
        * saturate(1.0 - position.w / SMOOTH_DISTANCE);
    if size < 0.75 || surface_is_glass(surface) || frame.orthographic != 0u {
        return normal;
    }
    let rec = grids[surface_grid(surface)];
    let last = vec2<i32>(frame.extent) - 1;
    var sum = normal;
    for(var index = 0; index < SMOOTH_TAPS; index++) {
        let reach = sqrt((f32(index) + 0.5) / f32(SMOOTH_TAPS));
        let angle = f32(index) * GOLDEN_ANGLE;
        let offset = vec2<f32>(cos(angle), sin(angle)) * (size * reach);
        let tap = clamp(px + vec2<i32>(round(offset)), vec2<i32>(0), last);
        let tap_surface = textureLoad(gbuffer_surface, tap, 0).x;
        let weight = 1.0 - reach;
        if tap_surface == surface {
            sum += normal * weight;
            continue;
        }
        let tap_position = textureLoad(gbuffer_position, tap, 0);
        if surface_is_glass(tap_surface) || tap_position.w <= 0.0
            || abs(tap_position.w - position.w) > 0.5 * frame.voxel_size {
            continue;
        }
        if surface_grid(tap_surface) == surface_grid(surface) {
            sum += grid_to_world_normal(rec, face_normal(surface_face(tap_surface))) * weight;
        } else {
            sum += surface_normal(tap_surface) * weight;
        }
    }
    return normalize(sum);
}

// The share of the ambient light that arrives at a surface point: the mean,
// over rays spread by the cosine about `normal`, of how far each gets before
// something stops it, as a share of the ambient distance, so a crease is
// dark, a wall a few metres off dims a little and open ground is fully lit.
// A ray from below counts for less than one from above, and one that points
// into the face the point lies on gets nowhere. `origin` lies half a voxel
// off the face, where the nearest thing a ray finds is not the face itself.
// Adds its rays and their steps to `counts`.
fn ambient_share(
    vpx: vec2<i32>,
    origin: vec3<f32>,
    face: vec3<f32>,
    normal: vec3<f32>,
    counts: ptr<function, vec4<u32>>,
) -> f32 {
    var arrived = 0.0;
    for(var r = 0u; r < frame.ao_rays; r++) {
        let direction = cosine_hemisphere(rand2(vec2<u32>(vpx), 101u + r * 7u), normal);
        let incoming = mix(AMBIENT_FROM_BELOW, 1.0, direction.y * 0.5 + 0.5);
        var reach = 0.0;
        if dot(direction, face) > 0.0 {
            let steps_before = trace_steps;
            var t_hit: f32;
            reach = 1.0;
            if world_trace_first(origin, direction, frame.ao_distance, &t_hit) {
                reach = saturate(t_hit / frame.ao_distance);
            }
            (*counts).z += 1u;
            (*counts).w += trace_steps - steps_before;
        }
        arrived += incoming * mix(1.0, reach, saturate(frame.ao_intensity));
    }
    return arrived / f32(frame.ao_rays);
}

// The share of the pixels a light that would add `brightness` to the pixel
// `vpx` is traced for, zero where this pixel is not among them; `salt` tells
// the lights of a pixel apart. What is traced is divided by the share.
fn traced_share(vpx: vec2<i32>, brightness: f32, salt: u32) -> f32 {
    let share = brightness * frame.exposure / FAINT_LIGHT_HIGH;
    if share >= 1.0 {
        return 1.0;
    }
    if share <= FAINT_LIGHT_SHARE {
        return 0.0;
    }
    return select(0.0, share, rand2(vec2<u32>(vpx), salt).x < share);
}

// Whether a local light cannot light the point `p` of a surface that faces
// along `face` wherever within its size it is aimed at: it lies further than
// its range, or behind the surface.
fn out_of_reach(light: Light, p: vec3<f32>, face: vec3<f32>) -> bool {
    if light.kind == KIND_DIRECTIONAL {
        return false;
    }
    let away = light.position - p;
    let reach = light.range + light.source_radius;
    return dot(away, away) > reach * reach || dot(away, face) < -light.source_radius;
}

// Whether one shadow ray from `p` along the sample `s` reaches its light: 1
// when nothing blocks it, 0 when something does. Adds the ray and its steps
// to `counts`.
fn shadow_ray(
    p: vec3<f32>,
    self_p: vec3<f32>,
    s: LightSample,
    self_grid: u32,
    counts: ptr<function, vec4<u32>>,
) -> f32 {
    let steps_before = trace_steps;
    let blocked = world_trace_any(p, self_p, s.direction, s.t_max, self_grid);
    (*counts).x += 1u;
    (*counts).y += trace_steps - steps_before;
    return select(1.0, 0.0, blocked);
}

// The share of `light` that `p` sees past what blocks it, `s` being the
// sample aimed through the point `base` of the light's extent. A hard light
// takes that one ray. A soft one takes a second through the opposite point
// as well, and where the two disagree the point lies in a penumbra and
// PENUMBRA_RAYS more, spread over the extent by the R2 sequence, give the
// share, so a soft shadow edge reaches the denoiser as a gradient instead of
// a coin toss per pixel. Adds the rays and their steps to `counts`.
fn shadow_visibility(
    light: Light,
    p: vec3<f32>,
    self_p: vec3<f32>,
    s: LightSample,
    base: vec3<f32>,
    self_grid: u32,
    counts: ptr<function, vec4<u32>>,
) -> f32 {
    let first = shadow_ray(p, self_p, s, self_grid, counts);
    if frame.shadow_softness <= 0.0 {
        return first;
    }
    var seen = first;
    var rays = 1.0;
    let opposite = light_toward(light, p, (1.0 - base * 2.0) * frame.shadow_softness);
    if opposite.valid && opposite.t_max > 0.0 {
        let second = shadow_ray(p, self_p, opposite, self_grid, counts);
        if second == first {
            return first;
        }
        seen += second;
        rays += 1.0;
    }
    for(var k = 1u; k <= PENUMBRA_RAYS; k++) {
        let point = fract(base + f32(k) * PENUMBRA_STEP);
        let extra = light_toward(light, p, (point * 2.0 - 1.0) * frame.shadow_softness);
        if !extra.valid || extra.t_max <= 0.0 {
            continue;
        }
        seen += shadow_ray(p, self_p, extra, self_grid, counts);
        rays += 1.0;
    }
    return seen / rays;
}

// The light of every light of the pixel's tile that arrives at a surface
// point, per unit of surface colour. Each light is aimed at through a point
// jittered within its size, weighs in by the cosine to `normal` and its
// falloff, and counts in full or not at all by one shadow ray, which smoke
// dims. Adds its rays and their steps to `counts`.
fn direct_light(
    vpx: vec2<i32>,
    px: vec2<i32>,
    p: vec3<f32>,
    self_p: vec3<f32>,
    face: vec3<f32>,
    normal: vec3<f32>,
    self_grid: u32,
    counts: ptr<function, vec4<u32>>,
) -> vec3<f32> {
    let cluster_base = cluster_base_of(px);
    var sum = vec3<f32>(0.0);
    for(var word = 0u; word < frame.light_words; word++) {
        var bits = clusters[cluster_base + word];
        while bits != 0u {
            let bit = firstTrailingBit(bits);
            bits &= ~(1u << bit);
            let i = word * 32u + bit;
            let light = lights[i];
            if (light.flags & FLAG_LIGHTS_SCENE) == 0u || out_of_reach(light, p, face) {
                continue;
            }
            let base = rand3(vec2<u32>(vpx), i * 3u + 1u);
            let jitter = (base * 2.0 - 1.0) * frame.shadow_softness;
            let s = light_toward(light, p, jitter);
            if !s.valid {
                continue;
            }
            let incoming = dot(normal, s.direction);
            if incoming <= 0.0 || dot(face, s.direction) <= 0.0 {
                continue;
            }
            var arriving = light.radiance * (incoming * s.attenuation * (1.0 / PI));
            let chance = traced_share(vpx, arriving.r + arriving.g + arriving.b, i * 3u + 4001u);
            if chance <= 0.0 {
                continue;
            }
            arriving /= chance;
            var visible = 1.0;
            if (light.flags & FLAG_SHADOW) != 0u && s.t_max > 0.0 {
                visible = shadow_visibility(light, p, self_p, s, base, self_grid, counts);
                if visible > 0.0 && frame.volume_shadows != 0u {
                    visible *= particle_transmittance(p, s.direction, s.t_max, 0.0);
                }
            }
            sum += arriving * visible;
        }
    }
    return sum;
}

// Traces the light of one half resolution pixel and returns its ray counts.
fn trace_pixel(vpx: vec2<i32>) -> vec4<u32> {
    let px = representative_pixel(vpx);
    let position = textureLoad(gbuffer_position, px, 0);
    if position.w <= 0.0 {
        textureStore(light_out, vpx, vec4<f32>(0.0, 0.0, 0.0, 1.0));
        return vec4<u32>(0u);
    }
    let surface = textureLoad(gbuffer_surface, px, 0).x;
    let self_grid = surface_grid(surface);
    let face = surface_normal(surface);
    let normal = smoothed_normal(px, position, surface, face);
    let p = position.xyz + face * (1e-3 * frame.voxel_size);
    let self_p = position.xyz + face * (0.5 * frame.voxel_size);

    var counts = vec4<u32>(0u);
    let direct = direct_light(vpx, px, p, self_p, face, normal, self_grid, &counts);
    var ambient = mix(AMBIENT_FROM_BELOW, 1.0, normal.y * 0.5 + 0.5);
    if frame.ao_rays > 0u {
        ambient = ambient_share(vpx, self_p, face, normal, &counts);
    }
    textureStore(light_out, vpx, vec4<f32>(direct, ambient));
    return counts;
}

// Traces one half resolution pixel and records the workgroup's ray counts while profiling.
@compute @workgroup_size(8, 8, 1)
fn main(
    @builtin(global_invocation_id) thread_id: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    var counts = vec4<u32>(0u);
    if all(thread_id.xy < visibility_extent()) {
        counts = trace_pixel(vec2<i32>(thread_id.xy));
    }
    if frame.profile_rays != 0u {
        record_ray_stats(counts, local);
    }
}
