// Integrates the froxel light front to back along each column of the fog
// volume: every cell holds the light the fog scatters toward the camera from
// the camera to the far side of its slice, attenuated by the closed-form
// transmittance in front of it and tinted by the fog colour. Needs frame.wgsl
// and fog.wgsl.

@group(1) @binding(0) var froxel_light: texture_3d<f32>;
@group(1) @binding(1) var integrated: texture_storage_3d<rgba16float, write>;

// Writes the integrated light of one froxel column.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    if (any(thread_id.xy >= FROXEL_DIMS.xy)) {
        return;
    }
    let ray = froxel_ray((vec2<f32>(thread_id.xy) + 0.5) / vec2<f32>(FROXEL_DIMS.xy));
    let slices = f32(FROXEL_DIMS.z);
    var sum = vec3<f32>(0.0);
    for (var z = 0u; z < FROXEL_DIMS.z; z++) {
        let near = froxel_distance(f32(z) / slices);
        let far = froxel_distance(f32(z + 1u) / slices);
        let front = fog_transmittance(ray.origin, ray.direction, near);
        let opacity = 1.0 - fog_transmittance(ray.origin + ray.direction * near, ray.direction, far - near);
        let cell = vec3<u32>(thread_id.xy, z);
        sum += textureLoad(froxel_light, cell, 0).rgb * (front * opacity);
        textureStore(integrated, cell, vec4<f32>(sum * frame.fog_color, 1.0));
    }
}
