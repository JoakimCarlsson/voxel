// Lights each particle once, as an order one spherical harmonic per channel.
// A particle with ray-free lighting gets the share of the sky's ambient light
// that reaches it instead, in the first coefficient. Needs frame.wgsl,
// trace.wgsl, sky_light.wgsl, noise.wgsl, lighting.wgsl, light_sample.wgsl,
// particle_volume.wgsl and particle.wgsl.

@group(1) @binding(0) var<storage, read> particles: array<Particle>;
@group(1) @binding(1) var<storage, read> particle_styles: array<ParticleStyle>;
@group(1) @binding(2) var<storage, read_write> particle_lighting: array<ParticleLighting>;
@group(1) @binding(3) var<uniform> particle_count: vec4<u32>;

const AMBIENT_FLOOR: f32 = 0.25;

fn sh_basis(direction: vec3<f32>) -> vec4<f32> {
    return vec4<f32>(SH_BAND0, SH_BAND1 * direction.y, SH_BAND1 * direction.z, SH_BAND1 * direction.x);
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let index = thread_id.x;
    if (index >= particle_count.x) {
        return;
    }
    let particle = particles[index];
    let style = particle_styles[particle.style];
    var lighting = ParticleLighting(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    if (style.shading == SHADING_UNLIT) {
        particle_lighting[index] = lighting;
        return;
    }
    let p = particle.position;
    let sky_share = sky_light(p);
    if (style.shading == SHADING_ANALYTIC) {
        lighting.red.x = sky_share;
        particle_lighting[index] = lighting;
        return;
    }
    let self_shadow = style.shading == SHADING_VOLUMETRIC && (style.flags & STYLE_SELF_SHADOW) != 0u;
    let start = particle.size * 0.25;

    var occlusion = 1.0;
    if (self_shadow) {
        occlusion = mix(AMBIENT_FLOOR, 1.0, particle_transmittance(p, vec3<f32>(0.0, 1.0, 0.0), 1e4, start));
    }
    let ambient = frame.ambient * (sky_share * occlusion / (SH_IRRADIANCE0 * SH_BAND0));
    lighting.red.x += ambient.r * SH_BAND0;
    lighting.green.x += ambient.g * SH_BAND0;
    lighting.blue.x += ambient.b * SH_BAND0;

    for (var l = 0u; l < frame.light_count; l++) {
        let light = lights[l];
        if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        let s = sample_light(light, p, vec2<f32>(0.0));
        if (!s.valid) {
            continue;
        }
        var visibility = 1.0;
        if ((style.flags & STYLE_RECEIVE_SHADOWS) != 0u && (light.flags & FLAG_SHADOW) != 0u
            && world_trace_any(p, p, s.sampled, s.t_max, NO_GRID)) {
            visibility = 0.0;
        }
        if (visibility > 0.0 && self_shadow) {
            visibility *= particle_transmittance(p, s.sampled, s.t_max, start);
        }
        if (visibility <= 0.0) {
            continue;
        }
        let radiance = light.radiance * (s.attenuation * visibility);
        let basis = sh_basis(s.direction);
        lighting.red += radiance.r * basis;
        lighting.green += radiance.g * basis;
        lighting.blue += radiance.b * basis;
    }
    particle_lighting[index] = lighting;
}
