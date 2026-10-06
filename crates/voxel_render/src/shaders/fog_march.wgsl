// One jittered ray per fog pixel, marched in six steps with a single light
// chosen per ray by importance. Needs fog.wgsl and fog_shadow.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var fog_noisy: texture_storage_2d<rgba16float, write>;
@group(1) @binding(2) var sun_visibility: texture_3d<f32>;

const FOG_STEPS: u32 = 12u;
const FOG_TRACE_PERIOD: u32 = 6u;
const FOG_MINIMUM_SIGMA: f32 = 1e-5;
const FOG_BAKED_TOLERANCE: f32 = 0.1;
const FOG_LIGHT_SLOTS: u32 = 8u;
const FOG_FOCUS_WEIGHT: f32 = 0.75;
const FOG_FOCUS_MINIMUM_DISTANCE: f32 = 1.0;

struct FogFocus {
    along: f32,
    distance: f32,
    angle_begin: f32,
    angle_end: f32,
}

struct Unshadowed {
    radiance: vec3<f32>,
    lit: LightSample,
}

fn unshadowed(light: Light, p: vec3<f32>, view_direction: vec3<f32>) -> Unshadowed {
    var result: Unshadowed;
    result.radiance = vec3<f32>(0.0);
    result.lit.valid = false;
    if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
        return result;
    }
    result.lit = sample_light(light, p, vec2<f32>(0.0));
    if (!result.lit.valid) {
        return result;
    }
    result.radiance = light.radiance * (result.lit.attenuation * fog_phase(dot(view_direction, result.lit.direction)));
    return result;
}

struct BakedVisibility {
    value: f32,
    agrees: bool,
}

fn baked_cell(index: vec3<i32>) -> f32 {
    return textureLoad(sun_visibility, index, 0).x;
}

fn baked_sun_visibility(p: vec3<f32>) -> BakedVisibility {
    let last = vec3<i32>(fog_shadow.dims) - 1;
    let g = clamp((p - fog_shadow.origin) / fog_shadow.cell - 0.5, vec3<f32>(0.0), vec3<f32>(last));
    let base = min(vec3<i32>(floor(g)), last);
    let next = min(base + 1, last);
    let f = g - vec3<f32>(base);
    let c000 = baked_cell(vec3<i32>(base.x, base.y, base.z));
    let c100 = baked_cell(vec3<i32>(next.x, base.y, base.z));
    let c010 = baked_cell(vec3<i32>(base.x, next.y, base.z));
    let c110 = baked_cell(vec3<i32>(next.x, next.y, base.z));
    let c001 = baked_cell(vec3<i32>(base.x, base.y, next.z));
    let c101 = baked_cell(vec3<i32>(next.x, base.y, next.z));
    let c011 = baked_cell(vec3<i32>(base.x, next.y, next.z));
    let c111 = baked_cell(vec3<i32>(next.x, next.y, next.z));
    let low = min(min(min(c000, c100), min(c010, c110)), min(min(c001, c101), min(c011, c111)));
    let high = max(max(max(c000, c100), max(c010, c110)), max(max(c001, c101), max(c011, c111)));
    let near_plane = mix(mix(c000, c100, f.x), mix(c010, c110, f.x), f.y);
    let far_plane = mix(mix(c001, c101, f.x), mix(c011, c111, f.x), f.y);
    return BakedVisibility(mix(near_plane, far_plane, f.z), high - low < FOG_BAKED_TOLERANCE);
}

struct FogLights {
    index: array<u32, 8>,
    count: u32,
}

fn ray_lights(origin: vec3<f32>, direction: vec3<f32>, t_end: f32) -> FogLights {
    var found: FogLights;
    found.count = 0u;
    for (var l = 0u; l < frame.light_count && found.count < FOG_LIGHT_SLOTS; l++) {
        let light = lights[l];
        if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        if (light.kind != KIND_DIRECTIONAL) {
            let along = clamp(dot(light.position - origin, direction), 0.0, t_end);
            let closest = origin + direction * along;
            let offset = light.position - closest;
            if (dot(offset, offset) > light.range * light.range) {
                continue;
            }
        }
        found.index[found.count] = l;
        found.count += 1u;
    }
    return found;
}

fn ray_focus(candidates: FogLights, origin: vec3<f32>, direction: vec3<f32>, t_end: f32) -> FogFocus {
    var focus = FogFocus(0.0, 1.0, 0.0, 0.0);
    var best = 0.0;
    for (var i = 0u; i < candidates.count; i++) {
        let light = lights[candidates.index[i]];
        if (light.kind == KIND_DIRECTIONAL) {
            continue;
        }
        let along = clamp(dot(light.position - origin, direction), 0.0, t_end);
        let offset = light.position - (origin + direction * along);
        let distance = max(length(offset), FOG_FOCUS_MINIMUM_DISTANCE);
        let score = luminance(light.radiance) / (distance * distance);
        if (score > best) {
            best = score;
            focus.along = along;
            focus.distance = distance;
        }
    }
    if (best > 0.0) {
        focus.angle_begin = atan(-focus.along / focus.distance);
        focus.angle_end = atan((t_end - focus.along) / focus.distance);
    }
    return focus;
}

fn focused_distance(focus: FogFocus, u: f32, t_end: f32) -> f32 {
    let uniform_distance = u * t_end;
    if (focus.angle_end <= focus.angle_begin) {
        return uniform_distance;
    }
    let angle = mix(focus.angle_begin, focus.angle_end, u);
    let focused = clamp(focus.along + focus.distance * tan(angle), 0.0, t_end);
    return mix(uniform_distance, focused, FOG_FOCUS_WEIGHT);
}

struct FogShadow {
    sun: u32,
    light: u32,
    visibility: f32,
    trace: bool,
}

fn sampled_light(candidates: FogLights, p: vec3<f32>, view_direction: vec3<f32>, choice: f32, shadow: ptr<function, FogShadow>) -> vec3<f32> {
    var total = 0.0;
    for (var i = 0u; i < candidates.count; i++) {
        total += luminance(unshadowed(lights[candidates.index[i]], p, view_direction).radiance);
    }
    if (total <= 0.0) {
        return vec3<f32>(0.0);
    }
    var ticket = choice * total;
    for (var i = 0u; i < candidates.count; i++) {
        let index = candidates.index[i];
        let light = lights[index];
        let candidate = unshadowed(light, p, view_direction);
        let weight = luminance(candidate.radiance);
        if (weight <= 0.0) {
            continue;
        }
        ticket -= weight;
        if (ticket <= 0.0) {
            if (index == (*shadow).sun) {
                let baked = baked_sun_visibility(p);
                if (baked.agrees) {
                    return candidate.radiance * (baked.value * total / weight);
                }
            }
            if ((*shadow).trace || (*shadow).light != index) {
                (*shadow).visibility = fog_light_visibility(light, p, candidate.lit);
                (*shadow).light = index;
            }
            return candidate.radiance * ((*shadow).visibility * total / weight);
        }
    }
    return vec3<f32>(0.0);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let vpx = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= fog_extent())) {
        return;
    }
    if (frame.fog_enabled == 0u) {
        textureStore(fog_noisy, vpx, vec4<f32>(0.0, 0.0, 0.0, 1.0));
        return;
    }
    let px = min(fog_representative_pixel(vpx), vec2<i32>(frame.extent) - 1);
    let surface = textureLoad(gbuffer_position, px, 0);
    let ray = pixel_ray(px);
    let t_end = select(frame.fog_distance, min(surface.w, frame.fog_distance), surface.w > 0.0);
    let jitter = fog_noise(vec2<u32>(vpx), 211u);
    let ambient = frame.ambient * (frame.fog_ambient / FOG_PI);
    let candidates = ray_lights(ray.origin, ray.direction, t_end);
    let focus = ray_focus(candidates, ray.origin, ray.direction, t_end);
    let phase_offset = (u32(vpx.x >> 3u) + u32(vpx.y >> 3u) * 2u + frame.frame_index) % FOG_TRACE_PERIOD;
    let choice = fog_noise(vec2<u32>(vpx), 300u);
    var shadow: FogShadow;
    shadow.sun = fog_sun_light();
    shadow.light = 0xFFFFFFFFu;
    shadow.visibility = 1.0;
    shadow.trace = true;
    var transmittance = 1.0;
    var scattered = vec3<f32>(0.0);
    for (var i = 0u; i < FOG_STEPS; i++) {
        let begin = focused_distance(focus, f32(i) / f32(FOG_STEPS), t_end);
        let end = focused_distance(focus, f32(i + 1u) / f32(FOG_STEPS), t_end);
        let dt = end - begin;
        let p = ray.origin + ray.direction * focused_distance(focus, (f32(i) + jitter) / f32(FOG_STEPS), t_end);
        let sigma = fog_sigma(p);
        if (sigma < FOG_MINIMUM_SIGMA) {
            continue;
        }
        shadow.trace = ((i + phase_offset) % FOG_TRACE_PERIOD) == 0u;
        let radiance = sampled_light(candidates, p, ray.direction, choice, &shadow) + ambient;
        let absorbed = 1.0 - exp(-sigma * dt);
        scattered += transmittance * absorbed * radiance * frame.fog_color;
        transmittance *= 1.0 - absorbed;
    }
    textureStore(fog_noisy, vpx, vec4<f32>(scattered, transmittance));
}
