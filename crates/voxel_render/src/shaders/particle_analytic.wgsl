// Ray-free particle lighting: a share of the ambient light plus a forward
// scattering lobe per light. Needs frame.wgsl, light_sample.wgsl and particle.wgsl.

fn analytic_henyey_greenstein(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(1.0 + g2 - 2.0 * g * cos_theta, 1.5));
}

fn particle_analytic_radiance(
    position: vec3<f32>,
    view_direction: vec3<f32>,
    ambient_share: f32,
    anisotropy: f32,
    scatter_floor: f32,
) -> vec3<f32> {
    var radiance = frame.ambient * ambient_share;
    for (var index = 0u; index < frame.light_count; index++) {
        let light = lights[index];
        if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        let s = sample_light(light, position, vec2<f32>(0.0));
        if (!s.valid) {
            continue;
        }
        let phase = analytic_henyey_greenstein(dot(view_direction, s.direction), anisotropy);
        radiance += light.radiance * (s.attenuation * (phase + scatter_floor));
    }
    return radiance;
}
