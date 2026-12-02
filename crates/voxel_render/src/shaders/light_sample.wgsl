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
// The shadow ray of a point or spot light ends twice its source radius short
// of the sampled point: what lies that near is the emitter and its fitting, so
// a light may sit inside the voxels of its own lamp without being shadowed by
// them.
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
    s.t_max = segment_length - max(2.0 * light.source_radius, 1e-3);
    return s;
}

// The ray from `p` toward `light` for the diffuse light pass: `jitter`, each
// component in [-1, 1], moves the point of a local light that is aimed at
// within its source radius, or tilts the direction of a directional light by
// its angular radius, which spreads the edge of a shadow into a penumbra over
// the frames. The falloff and the cone are those of the jittered point.
// `sampled` is the direction too, and `valid` is false when the light cannot
// reach `p`. The shadow ray of a local light ends twice its source radius
// short of the point, as in `sample_light`.
fn light_toward(light: Light, p: vec3<f32>, jitter: vec3<f32>) -> LightSample {
    var s: LightSample;
    s.valid = true;
    s.attenuation = 1.0;
    s.angular_radius = light.source_radius;
    s.t_max = 1e6;
    if (light.kind == KIND_DIRECTIONAL) {
        s.direction = normalize(jitter * light.source_radius - light.direction);
        s.sampled = s.direction;
        if ((light.flags & FLAG_CLOUD_SHADOW) != 0u && frame.cloud_shadow_enabled != 0u) {
            s.attenuation = cloud_shadow_at(p);
        }
        return s;
    }
    let delta = light.position + jitter * light.source_radius - p;
    let d2 = dot(delta, delta);
    if (d2 < 0.01 || d2 > light.range * light.range) {
        s.valid = false;
        s.direction = vec3<f32>(0.0);
        s.sampled = vec3<f32>(0.0);
        return s;
    }
    let distance = sqrt(d2);
    s.direction = delta / distance;
    s.sampled = s.direction;
    s.angular_radius = light.source_radius / distance;
    s.attenuation = windowed_inverse_square(d2, light.inv_range_sq);
    if (light.kind == KIND_SPOT) {
        s.attenuation *= spot_cone(dot(-s.direction, light.direction), light.spot_scale, light.spot_offset);
    }
    s.valid = s.attenuation > 0.0;
    s.t_max = distance - max(2.0 * light.source_radius, 1e-3);
    return s;
}

// The word of the light clusters where the 8x8 pixel tile holding `px` starts.
fn cluster_base_of(px: vec2<i32>) -> u32 {
    let tile = vec2<u32>(px) / 8u;
    return (tile.y * frame.tile_count_x + tile.x) * frame.light_words;
}
