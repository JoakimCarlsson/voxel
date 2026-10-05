// Picks a direction toward a light and its attenuation. Needs frame.wgsl,
// lighting.wgsl and noise.wgsl.

@group(0) @binding(9) var<storage, read_write> clusters: array<u32>;

struct LightSample {
    valid: bool,
    direction: vec3<f32>,
    sampled: vec3<f32>,
    attenuation: f32,
    angular_radius: f32,
    t_max: f32,
}

// Samples `light` from `p` through the disc offset `disc`; `valid` is false when the light cannot reach `p`.
fn sample_light(light: Light, p: vec3<f32>, disc: vec2<f32>) -> LightSample {
    var s: LightSample;
    s.valid = true;
    s.attenuation = 1.0;
    s.angular_radius = light.source_radius;
    s.t_max = 1e6;
    if (light.kind == KIND_DIRECTIONAL) {
        s.direction = -light.direction;
        if ((light.flags & FLAG_CLOUD_SHADOW) != 0u && frame.cloud_shadow_enabled != 0u) {
            s.attenuation = cloud_shadow_at(p);
        }
        let axes = tangent_frame(s.direction);
        s.sampled = normalize(s.direction + (axes.tangent * disc.x + axes.bitangent * disc.y) * light.source_radius);
        return s;
    }
    let delta = light.position - p;
    let d2 = dot(delta, delta);
    if (d2 > light.range * light.range) {
        s.valid = false;
        s.direction = vec3<f32>(0.0);
        s.sampled = vec3<f32>(0.0);
        return s;
    }
    let inverse_distance = inverseSqrt(max(d2, 1e-8));
    s.direction = delta * inverse_distance;
    s.angular_radius = light.source_radius * inverse_distance;
    s.attenuation = windowed_inverse_square(d2, light.inv_range_sq);
    if (light.kind == KIND_SPOT) {
        s.attenuation *= spot_cone(dot(-s.direction, light.direction), light.spot_scale, light.spot_offset);
        if (s.attenuation <= 0.0) {
            s.valid = false;
            s.sampled = s.direction;
            return s;
        }
    }
    let axes = tangent_frame(s.direction);
    let target_point = light.position + (axes.tangent * disc.x + axes.bitangent * disc.y) * light.source_radius;
    let segment = target_point - p;
    let segment_length = length(segment);
    s.sampled = segment / segment_length;
    s.t_max = segment_length - 1e-3;
    return s;
}

// The word of the light clusters where the 8x8 pixel tile holding `px` starts.
fn cluster_base_of(px: vec2<i32>) -> u32 {
    let tile = vec2<u32>(px) / 8u;
    return (tile.y * frame.tile_count_x + tile.x) * frame.light_words;
}
