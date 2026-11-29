// Jittered shadow and ambient rays at half resolution, with a count of the
// rays and the volume steps they took while a profile is recording. Needs
// frame.wgsl, trace.wgsl, sky_light.wgsl, lighting.wgsl, noise.wgsl,
// light_sample.wgsl and particle_volume.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2) var gbuffer_material: texture_2d<f32>;
@group(1) @binding(3) var visibility_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(4) var<storage, read_write> ray_stats: array<atomic<u32>>;

var<workgroup> group_counts: array<atomic<u32>, 4>;

// Adds `value` to the 64 bit counter at words `low` and `low + 1`.
fn add_wide(low: u32, value: u32) {
    let previous = atomicAdd(&ray_stats[low], value);
    if (previous + value < previous) {
        atomicAdd(&ray_stats[low + 1u], 1u);
    }
}

// Sums the counts of a workgroup and adds them to the counters: the shadow
// rays, their steps, the occlusion rays and their steps.
fn record_ray_stats(counts: vec4<u32>, local: u32) {
    if (local < 4u) {
        atomicStore(&group_counts[local], 0u);
    }
    workgroupBarrier();
    atomicAdd(&group_counts[0], counts.x);
    atomicAdd(&group_counts[1], counts.y);
    atomicAdd(&group_counts[2], counts.z);
    atomicAdd(&group_counts[3], counts.w);
    workgroupBarrier();
    if (local == 0u) {
        atomicAdd(&ray_stats[0], atomicLoad(&group_counts[0]));
        add_wide(1u, atomicLoad(&group_counts[1]));
        atomicAdd(&ray_stats[3], atomicLoad(&group_counts[2]));
        add_wide(4u, atomicLoad(&group_counts[3]));
    }
}

// The share of the ambient light short rays over the hemisphere of `normal`
// leave at `p`, with no sky light volume: one minus the share of them
// something blocks within the occlusion distance, scaled by its intensity.
// Adds its rays and their steps to `counts`.
fn occlusion_share(
    vpx: vec2<i32>,
    p: vec3<f32>,
    self_p: vec3<f32>,
    normal: vec3<f32>,
    self_grid: u32,
    counts: ptr<function, vec4<u32>>,
) -> f32 {
    var occluded = 0.0;
    for (var r = 0u; r < frame.ao_rays; r++) {
        let direction = cosine_hemisphere(rand2(vec2<u32>(vpx), 101u + r * 7u), normal);
        let steps_before = trace_steps;
        if (world_trace_any(p, self_p, direction, frame.ao_distance, self_grid)) {
            occluded += 1.0;
        } else if (frame.volume_shadows != 0u) {
            occluded += 1.0 - particle_transmittance(p, direction, frame.ao_distance, 0.0);
        }
        (*counts).z += 1u;
        (*counts).w += trace_steps - steps_before;
    }
    return 1.0 - frame.ao_intensity * occluded / f32(frame.ao_rays);
}

// The share of the sky's ambient light that short rays over the hemisphere of
// `normal` leave at `p`. A ray that ends in open space leaves the light as it
// is, and one that hits something dims it by how near the hit is, so a crease
// darkens and a wall a few metres off barely counts; the sky light volume has
// already accounted for the walls of a cave. The composite multiplies this
// with what the volume holds in front of the surface, which carries no noise
// and so is kept out of the denoiser, whose history would hold a change of
// light back for half a second. Adds its rays and their steps to `counts`.
fn contact_share(
    vpx: vec2<i32>,
    p: vec3<f32>,
    self_p: vec3<f32>,
    normal: vec3<f32>,
    self_grid: u32,
    counts: ptr<function, vec4<u32>>,
) -> f32 {
    var kept = 0.0;
    for (var r = 0u; r < frame.ao_rays; r++) {
        let direction = cosine_hemisphere(rand2(vec2<u32>(vpx), 101u + r * 7u), normal);
        let steps_before = trace_steps;
        var hit: Hit;
        if (world_trace_any_hit(p, self_p, direction, frame.ao_distance, self_grid, &hit)) {
            kept += saturate(hit.t / frame.ao_distance);
        } else if (frame.volume_shadows != 0u) {
            kept += particle_transmittance(p, direction, frame.ao_distance, 0.0);
        } else {
            kept += 1.0;
        }
        (*counts).z += 1u;
        (*counts).w += trace_steps - steps_before;
    }
    return mix(1.0, kept / f32(frame.ao_rays), saturate(frame.ao_intensity));
}

// Traces the visibility of one half resolution pixel and returns its ray counts.
// A light counts for a surface that faces its centre, as in the lighting pass,
// whichever point of its disc the shadow ray aims at: a point of the disc
// behind the surface is hidden by it and no ray is traced. Deciding by the
// sampled point instead would leave a face that grazes the light without a
// traced light in some frames, which reads as fully visible, and that leaks
// into its accumulated shadow.
fn trace_pixel(vpx: vec2<i32>) -> vec4<u32> {
    let px = representative_pixel(vpx);
    let position = textureLoad(gbuffer_position, px, 0);
    if (position.w <= 0.0) {
        textureStore(visibility_out, vpx, vec4<f32>(1.0, 1.0, 1.0, 0.0));
        return vec4<u32>(0u);
    }
    let surface = textureLoad(gbuffer_surface, px, 0).x;
    let self_grid = surface_grid(surface);
    let normal = surface_normal(surface);
    let p = position.xyz + normal * (1e-3 * frame.voxel_size);
    let self_p = position.xyz + normal * (0.5 * frame.voxel_size);
    let roughness = clamp(textureLoad(gbuffer_material, px, 0).r, 0.02, 1.0);
    let view = select(normalize(frame.camera_position - position.xyz), -frame.camera_forward, frame.orthographic != 0u);
    let n_dot_v = max(dot(normal, view), 1e-4);
    let cluster_base = cluster_base_of(px);

    var weights = vec4<f32>(0.0);
    var counts = vec4<u32>(0u);
    for (var word = 0u; word < frame.light_words; word++) {
        var bits = clusters[cluster_base + word];
        while (bits != 0u) {
            let bit = firstTrailingBit(bits);
            bits &= ~(1u << bit);
            let i = word * 32u + bit;
            let light = lights[i];
            if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
                continue;
            }
            let s = sample_light(light, p, disc_sample(rand2(vec2<u32>(vpx), i + 1u)) * frame.shadow_softness);
            if (!s.valid) {
                continue;
            }
            let n_dot_l = dot(normal, s.direction);
            if (n_dot_l <= 0.0) {
                continue;
            }
            var visible = 1.0;
            if ((light.flags & FLAG_SHADOW) != 0u) {
                if (dot(normal, s.sampled) <= 0.0) {
                    visible = 0.0;
                } else {
                    let steps_before = trace_steps;
                    if (world_trace_any(p, self_p, s.sampled, s.t_max, self_grid)) {
                        visible = 0.0;
                    } else if (frame.volume_shadows != 0u) {
                        visible = particle_transmittance(p, s.sampled, s.t_max, 0.0);
                    }
                    counts.x += 1u;
                    counts.y += trace_steps - steps_before;
                }
            }
            let diffuse_weight = luminance(light.radiance) * s.attenuation * n_dot_l;
            let specular_weight = diffuse_weight * specular_lobe(
                normal, view, s.direction, n_dot_v, n_dot_l, roughness,
                widened_roughness(roughness, s.angular_radius));
            weights += vec4<f32>(diffuse_weight * visible, diffuse_weight, specular_weight * visible, specular_weight);
        }
    }
    let diffuse_visibility = select(1.0, weights.x / weights.y, weights.y > 0.0);
    let specular_visibility = select(diffuse_visibility, weights.z / weights.w, weights.w > 0.0);

    var ambient_share = 1.0;
    if (frame.ao_rays > 0u) {
        if (frame.sky_cascades != 0u) {
            ambient_share = contact_share(vpx, p, self_p, normal, self_grid, &counts);
        } else {
            ambient_share = occlusion_share(vpx, p, self_p, normal, self_grid, &counts);
        }
    }
    textureStore(visibility_out, vpx, vec4<f32>(diffuse_visibility, specular_visibility, ambient_share, 0.0));
    return counts;
}

// Traces one half resolution pixel and records the workgroup's ray counts while profiling.
@compute @workgroup_size(8, 8, 1)
fn main(
    @builtin(global_invocation_id) thread_id: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    var counts = vec4<u32>(0u);
    if (all(thread_id.xy < visibility_extent())) {
        counts = trace_pixel(vec2<i32>(thread_id.xy));
    }
    if (frame.profile_rays != 0u) {
        record_ray_stats(counts, local);
    }
}
