// Mirror reflections of glossy, wet surfaces at half resolution. Needs
// frame.wgsl, trace.wgsl, sky_light.wgsl, noise.wgsl, lighting.wgsl,
// light_sample.wgsl, atmosphere.wgsl, sky.wgsl and fog.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2) var gbuffer_material: texture_2d<f32>;
@group(1) @binding(3) var reflection_light: texture_storage_2d<rgba16float, write>;

const REFLECTION_DISTANCE: f32 = 60.0;
const OVERCAST_SKY_GAIN: f32 = 1.5;

// The sky along `direction`, blended towards the ambient light as the cloud coverage rises.
fn reflected_environment(direction: vec3<f32>) -> vec3<f32> {
    var overcast = 0.0;
    if (frame.clouds_enabled != 0u) {
        overcast = saturate(frame.cloud_coverage * 1.15);
    }
    if (overcast >= 1.0) {
        return frame.ambient * OVERCAST_SKY_GAIN;
    }
    return mix(sky(direction), frame.ambient * OVERCAST_SKY_GAIN, overcast);
}

// The radiance seen along the mirror ray from `origin`; the sky and the
// ambient light count as far as the sky light volume says they reach.
fn reflected_radiance(origin: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
    var hit: Hit;
    if (!world_trace_closest(origin, direction, REFLECTION_DISTANCE, &hit)) {
        return reflected_environment(direction) * sky_light(origin + direction * REFLECTION_DISTANCE);
    }
    let record = grids[hit.grid];
    let color = palette_color(record.palette_offset, hit.material);
    let normal = grid_to_world_normal(record, face_normal(hit.face));
    let position = origin + direction * hit.t;
    var irradiance = vec3<f32>(0.0);
    for (var index = 0u; index < frame.light_count; index++) {
        let light = lights[index];
        if (light.kind != KIND_DIRECTIONAL || (light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        let s = sample_light(light, position, vec2<f32>(0.0));
        if (!s.valid) {
            continue;
        }
        let lambert = saturate(dot(normal, s.direction));
        if (lambert <= 0.0) {
            continue;
        }
        irradiance += light.radiance * (lambert * s.attenuation);
    }
    let lit = irradiance * (1.0 / 3.14159265) + frame.ambient * sky_surface_light(position, normal);
    let shaded = color.rgb * (lit + color.a);
    if (frame.fog_enabled == 0u) {
        return shaded;
    }
    let fog = fog_radiance() * sky_light(origin);
    return mix(fog, shaded, fog_transmittance(origin, direction, min(hit.t, frame.fog_distance)));
}

// Traces the mirror reflection of each glossy representative pixel.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let vpx = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= visibility_extent())) {
        return;
    }
    let px = min(representative_pixel(vpx), vec2<i32>(frame.extent) - 1);
    let position = textureLoad(gbuffer_position, px, 0);
    if (position.w <= 0.0 || textureLoad(gbuffer_material, px, 0).r >= REFLECTION_ROUGHNESS) {
        textureStore(reflection_light, vpx, vec4<f32>(0.0));
        return;
    }
    let normal = surface_normal(textureLoad(gbuffer_surface, px, 0).x);
    let view = select(normalize(frame.camera_position - position.xyz), -frame.camera_forward, frame.orthographic != 0u);
    let mirror = reflect(-view, normal);
    textureStore(reflection_light, vpx, vec4<f32>(reflected_radiance(position.xyz + normal * 0.03, mirror), 1.0));
}
