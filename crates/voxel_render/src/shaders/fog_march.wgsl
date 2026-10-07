// The light the fog scatters toward the camera, one ray per fog pixel. Each
// sky light takes one point along the ray, drawn in proportion to the light
// the fog scatters back unshadowed, and one shadow ray toward it; each point or spot light whose range the ray crosses takes a few points
// importance sampled by its inverse square falloff, each with its own shadow
// ray. Ambient light is the closed-form fog of the composite. Needs
// frame.wgsl, trace.wgsl, noise.wgsl, lighting.wgsl, light_sample.wgsl,
// particle_volume.wgsl and fog.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var fog_noisy: texture_storage_2d<rgba16float, write>;

const FOG_LIGHT_STEPS: u32 = 4u;
const FOG_IMPORTANCE_SOFTENING: f32 = 0.01;
const FOG_CONTRIBUTION_LIMIT: f32 = 1e-4;

struct Span {
    begin: f32,
    end: f32,
}

struct ImportanceSample {
    t: f32,
    inverse_probability: f32,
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

// The part of the ray from `origin` along `direction` up to `t_end` inside the range of `light`; empty when `end` is not past `begin`.
fn light_span(light: Light, origin: vec3<f32>, direction: vec3<f32>, t_end: f32) -> Span {
    let along = dot(light.position - origin, direction);
    let offset = light.position - (origin + direction * along);
    let half_chord_squared = light.range * light.range - dot(offset, offset);
    if (half_chord_squared <= 0.0) {
        return Span(0.0, 0.0);
    }
    let half_chord = sqrt(half_chord_squared);
    return Span(max(along - half_chord, 0.0), min(along + half_chord, t_end));
}

// A distance in `span` drawn in proportion to the inverse square distance to `light`, and the span length over that density.
fn importance_sample(light: Light, origin: vec3<f32>, direction: vec3<f32>, span: Span, u: f32) -> ImportanceSample {
    let nearest = dot(light.position - origin, direction);
    let offset = light.position - (origin + direction * nearest);
    let spread = sqrt(dot(offset, offset) + FOG_IMPORTANCE_SOFTENING);
    let angle_begin = atan((span.begin - nearest) / spread);
    let angle_end = atan((span.end - nearest) / spread);
    let t = nearest + spread * tan(mix(angle_begin, angle_end, u));
    let from_nearest = t - nearest;
    let density = spread / ((spread * spread + from_nearest * from_nearest) * (angle_end - angle_begin));
    return ImportanceSample(t, 1.0 / max(density, 1e-8));
}

// The light a sky light scatters along the ray to `t_end`, sampled at the
// distance where the fog's opacity reaches the share `u` of its opacity over
// the whole ray, so only the shadow ray varies from pixel to pixel.
fn sky_light_fog(light: Light, origin: vec3<f32>, direction: vec3<f32>, t_end: f32, u: f32, disc: vec2<f32>) -> vec3<f32> {
    let opacity = 1.0 - fog_transmittance(origin, direction, t_end);
    let t = fog_distance_at_depth(origin, direction, t_end, -log(max(1.0 - u * opacity, 1e-6)));
    let p = origin + direction * t;
    let s = sample_light(light, p, disc);
    if (!s.valid) {
        return vec3<f32>(0.0);
    }
    let weight = s.attenuation * fog_phase(dot(direction, s.direction)) * opacity;
    if (weight * luminance(light.radiance) <= FOG_CONTRIBUTION_LIMIT) {
        return vec3<f32>(0.0);
    }
    return light.radiance * (weight * fog_light_visibility(light, p, s));
}

// The light a point or spot light scatters along the ray, from the stratified samples starting at `u`.
fn local_light_fog(light: Light, origin: vec3<f32>, direction: vec3<f32>, t_end: f32, u: f32, disc: vec2<f32>) -> vec3<f32> {
    let span = light_span(light, origin, direction, t_end);
    if (span.end <= span.begin) {
        return vec3<f32>(0.0);
    }
    let limit = FOG_CONTRIBUTION_LIMIT / f32(FOG_LIGHT_STEPS);
    var scattered = vec3<f32>(0.0);
    for (var index = 0u; index < FOG_LIGHT_STEPS; index++) {
        let drawn = importance_sample(light, origin, direction, span, fract(u + f32(index) / f32(FOG_LIGHT_STEPS)));
        let p = origin + direction * drawn.t;
        let s = sample_light(light, p, disc);
        if (!s.valid) {
            continue;
        }
        let weight = s.attenuation * fog_phase(dot(direction, s.direction)) * fog_sigma(p)
            * fog_transmittance(origin, direction, drawn.t) * drawn.inverse_probability / f32(FOG_LIGHT_STEPS);
        if (weight * luminance(light.radiance) <= limit) {
            continue;
        }
        scattered += light.radiance * (weight * fog_light_visibility(light, p, s));
    }
    return scattered;
}

// Writes the light the fog scatters along the ray of one fog pixel.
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
    let ray = pixel_ray(px);
    let t_end = fog_reach(textureLoad(gbuffer_position, px, 0).w);
    let pixel = vec2<u32>(vpx);
    let u = fog_noise(pixel, 211u);
    let disc = disc_sample(vec2<f32>(fog_noise(pixel, 300u), fog_noise(pixel, 401u)));
    var scattered = vec3<f32>(0.0);
    for (var index = 0u; index < frame.light_count; index++) {
        let light = lights[index];
        if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        if (light.kind == KIND_DIRECTIONAL) {
            scattered += sky_light_fog(light, ray.origin, ray.direction, t_end, u, disc);
        } else {
            scattered += local_light_fog(light, ray.origin, ray.direction, t_end, u, disc);
        }
    }
    textureStore(fog_noisy, vpx, vec4<f32>(scattered * frame.fog_color, 1.0));
}
