// Bakes the sun's visibility into a volume over the scene, a slab per frame.

@group(1) @binding(0) var sun_visibility: texture_storage_3d<r32float, write>;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let cell = vec3<u32>(thread_id.xy, thread_id.z + fog_shadow.slice_begin);
    if (any(cell >= fog_shadow.dims)) {
        return;
    }
    let sun = fog_sun_light();
    if (sun == NO_FOG_SUN) {
        textureStore(sun_visibility, vec3<i32>(cell), vec4<f32>(1.0));
        return;
    }
    let p = fog_shadow.origin + (vec3<f32>(cell) + 0.5) * fog_shadow.cell;
    let light = lights[sun];
    let s = sample_light(light, p, vec2<f32>(0.0));
    if (!s.valid) {
        textureStore(sun_visibility, vec3<i32>(cell), vec4<f32>(1.0));
        return;
    }
    textureStore(sun_visibility, vec3<i32>(cell), vec4<f32>(fog_light_visibility(light, p, s)));
}
