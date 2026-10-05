// The baked sun visibility volume and the visibility of a light at a fog
// sample. Needs frame.wgsl, trace.wgsl, noise.wgsl, lighting.wgsl,
// light_sample.wgsl and particle_volume.wgsl.

struct FogShadowVolume {
    origin: vec3<f32>,
    cell: f32,
    dims: vec3<u32>,
    enabled: u32,
    slice_begin: u32,
}

@group(2) @binding(0) var<uniform> fog_shadow: FogShadowVolume;

const NO_FOG_SUN: u32 = 0xFFFFFFFFu;

fn fog_lights_scene(light: Light) -> bool {
    return (light.flags & FLAG_LIGHTS_SCENE) != 0u;
}

fn fog_sun_light() -> u32 {
    if (fog_shadow.enabled == 0u) {
        return NO_FOG_SUN;
    }
    for (var l = 0u; l < frame.light_count; l++) {
        let light = lights[l];
        if (light.kind == KIND_DIRECTIONAL && fog_lights_scene(light) && (light.flags & FLAG_SHADOW) != 0u) {
            return l;
        }
    }
    return NO_FOG_SUN;
}

fn fog_light_visibility(light: Light, p: vec3<f32>, s: LightSample) -> f32 {
    if ((light.flags & FLAG_SHADOW) != 0u && world_trace_any(p, p, s.sampled, s.t_max, NO_GRID)) {
        return 0.0;
    }
    if (frame.volume_shadows != 0u) {
        return particle_transmittance_coarse(p, s.sampled, s.t_max);
    }
    return 1.0;
}
