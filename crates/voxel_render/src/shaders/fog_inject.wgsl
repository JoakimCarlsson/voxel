// The light each froxel of the fog volume scatters toward the camera, per unit
// of extinction: one jittered point per froxel, one shadow ray toward each
// scene light that reaches it, blended into the froxel's reprojected history.
// Ambient light is the closed-form fog of the composite, scaled by the share of
// the sky's ambient light that reaches the froxel, kept beside its light.
// A froxel is lit no further along its ray than the surface the ray ends on:
// a slice is thicker than a roof, and a point behind the surface a pixel sees
// may stand in the sun on the far side of it, which would glow on the ceiling
// of a dark cave. A froxel that lies a slice or more behind that surface is not
// read through that pixel at all and keeps its history without tracing. Needs
// frame.wgsl, trace.wgsl, sky_light.wgsl, noise.wgsl,
// lighting.wgsl, light_sample.wgsl, particle_volume.wgsl and fog.wgsl.

@group(1) @binding(0) var history_in: texture_3d<f32>;
@group(1) @binding(1) var history_out: texture_storage_3d<rgba16float, write>;
@group(1) @binding(2) var gbuffer_position: texture_2d<f32>;

// How far in front of the surface its ray ends on a froxel is lit at most, in metres.
const FOG_SURFACE_GAP: f32 = 0.05;

const FOG_CONTRIBUTION_LIMIT: f32 = 1e-6;
const FROXEL_BLEND: f32 = 0.1;

// A froxel reads the sky light volume in one frame of this many, a whole slice
// at a time, and keeps what its history holds in the others; the blend makes
// up for the frames in between.
const FOG_SKY_PERIOD: u32 = 4u;
const FOG_SKY_BLEND: f32 = 0.35;

struct HistoryTap {
    valid: bool,
    light: vec4<f32>,
}

// The share of `light` that reaches `p` past the world and the smoke.
fn fog_light_visibility(light: Light, p: vec3<f32>, s: LightSample) -> f32 {
    if ((light.flags & FLAG_SHADOW) != 0u && world_trace_any(p, p, s.sampled, s.t_max, NO_GRID)) {
        return 0.0;
    }
    if (frame.volume_shadows != 0u) {
        return particle_transmittance_coarse(p, s.sampled, s.t_max);
    }
    return 1.0;
}

// The light the scene lights scatter at `p` toward the camera along `direction`,
// per unit of extinction, skipping lights whose share at extinction `sigma` is negligible.
fn in_scattered(p: vec3<f32>, direction: vec3<f32>, sigma: f32, disc: vec2<f32>) -> vec3<f32> {
    var scattered = vec3<f32>(0.0);
    for (var index = 0u; index < frame.light_count; index++) {
        let light = lights[index];
        if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        let s = sample_light(light, p, disc);
        if (!s.valid) {
            continue;
        }
        let weight = s.attenuation * fog_phase(dot(direction, s.direction));
        if (weight * sigma * luminance(light.radiance) <= FOG_CONTRIBUTION_LIMIT) {
            continue;
        }
        scattered += light.radiance * (weight * fog_light_visibility(light, p, s));
    }
    return scattered;
}

// The world position of the continuous froxel coordinate `cell`, counted in cells.
fn froxel_position(cell: vec3<f32>) -> vec3<f32> {
    let ray = froxel_ray(cell.xy / vec2<f32>(FROXEL_DIMS.xy));
    return ray.origin + ray.direction * froxel_distance(cell.z / f32(FROXEL_DIMS.z));
}

// The previous frame's light at the world position `p`, invalid when the
// previous view did not hold it or the camera is orthographic.
fn history_at(p: vec3<f32>) -> HistoryTap {
    var tap = HistoryTap(false, vec4<f32>(0.0));
    if (frame.orthographic != 0u) {
        return tap;
    }
    let clip = frame.prev_view_projection * vec4<f32>(p, 1.0);
    if (clip.w <= 1e-6) {
        return tap;
    }
    let ndc = clip.xy / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let depth = froxel_depth(length(p - frame.prev_camera_position));
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || depth > 1.0) {
        return tap;
    }
    let cell = vec3<f32>(uv * vec2<f32>(FROXEL_DIMS.xy), depth * f32(FROXEL_DIMS.z)) - 0.5;
    tap.valid = true;
    tap.light = froxel_trilinear(history_in, cell);
    return tap;
}

// Writes the accumulated light of one froxel.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    if (any(thread_id >= FROXEL_DIMS)) {
        return;
    }
    let key = vec2<u32>(thread_id.x + thread_id.z * FROXEL_DIMS.x, thread_id.y);
    let jitter = vec3<f32>(fog_noise(key, 17u), fog_noise(key, 29u), fog_noise(key, 43u));
    let disc = disc_sample(vec2<f32>(fog_noise(key, 300u), fog_noise(key, 401u)));
    let cell = vec3<f32>(thread_id) + jitter;
    let uv = cell.xy / vec2<f32>(FROXEL_DIMS.xy);
    let ray = froxel_ray(uv);
    let px = min(vec2<i32>(uv * vec2<f32>(frame.extent)), vec2<i32>(frame.extent) - 1);
    let surface = textureLoad(gbuffer_position, px, 0).w;
    var tap = HistoryTap(false, vec4<f32>(0.0));
    if (frame.fog_history_valid != 0u) {
        tap = history_at(froxel_position(vec3<f32>(thread_id) + 0.5));
    }
    let before = froxel_distance(f32(max(thread_id.z, 1u) - 1u) / f32(FROXEL_DIMS.z));
    if (surface > 0.0 && surface < before) {
        textureStore(history_out, thread_id, tap.light);
        return;
    }
    var distance = froxel_distance(cell.z / f32(FROXEL_DIMS.z));
    if (surface > 0.0) {
        distance = min(distance, max(surface - FOG_SURFACE_GAP, 0.0));
    }
    let p = ray.origin + ray.direction * distance;
    let scattered = in_scattered(p, ray.direction, fog_sigma(p), disc);
    if (!tap.valid) {
        textureStore(history_out, thread_id, vec4<f32>(scattered, sky_light(p)));
        return;
    }
    var sky_share = tap.light.a;
    if ((thread_id.z + frame.frame_index) % FOG_SKY_PERIOD == 0u) {
        sky_share = mix(sky_share, sky_light(p), FOG_SKY_BLEND);
    }
    textureStore(history_out, thread_id, vec4<f32>(mix(tap.light.rgb, scattered, FROXEL_BLEND), sky_share));
}
