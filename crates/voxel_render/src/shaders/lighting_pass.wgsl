// Unshadowed direct diffuse irradiance and specular at full resolution.
// Needs frame.wgsl, lighting.wgsl, noise.wgsl and light_sample.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2) var gbuffer_material: texture_2d<f32>;
@group(1) @binding(3) var irradiance_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(4) var specular_out: texture_storage_2d<rgba16float, write>;

// Accumulates the unshadowed irradiance and specular of every clustered light at one pixel.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    let position = textureLoad(gbuffer_position, px, 0);
    if (position.w <= 0.0) {
        textureStore(irradiance_out, px, vec4<f32>(0.0));
        textureStore(specular_out, px, vec4<f32>(0.0));
        return;
    }
    let normal = surface_normal(textureLoad(gbuffer_surface, px, 0).x);
    let p = position.xyz + normal * (1e-3 * frame.voxel_size);
    let roughness = clamp(textureLoad(gbuffer_material, px, 0).r, 0.02, 1.0);
    let view = select(normalize(frame.camera_position - position.xyz), -frame.camera_forward, frame.orthographic != 0u);
    let n_dot_v = max(dot(normal, view), 1e-4);

    let cluster_base = cluster_base_of(px);
    var irradiance = vec3<f32>(0.0);
    var specular = vec3<f32>(0.0);
    for (var word = 0u; word < frame.light_words; word++) {
        var bits = clusters[cluster_base + word];
        while (bits != 0u) {
            let bit = firstTrailingBit(bits);
            bits &= ~(1u << bit);
            let light = lights[word * 32u + bit];
            if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
                continue;
            }
            let s = sample_light(light, p, vec2<f32>(0.0));
            if (!s.valid) {
                continue;
            }
            let n_dot_l = dot(normal, s.direction);
            if (n_dot_l <= 0.0) {
                continue;
            }
            let energy = s.attenuation * n_dot_l;
            irradiance += light.radiance * energy;
            specular += light.radiance * (energy * specular_lobe(
                normal, view, s.direction, n_dot_v, n_dot_l, roughness,
                widened_roughness(roughness, s.angular_radius)));
        }
    }
    textureStore(irradiance_out, px, vec4<f32>(irradiance, 0.0));
    textureStore(specular_out, px, vec4<f32>(specular, 0.0));
}
