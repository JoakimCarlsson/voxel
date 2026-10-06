// Shadow of the clouds on the ground, as seen from the light that casts it.
// Needs frame.wgsl, atmosphere.wgsl and clouds.wgsl.

@group(1) @binding(4) var cloud_shadow_out: texture_storage_2d<r32float, write>;

const CLOUD_SHADOW_STEPS: u32 = 24u;
const CLOUD_SHADOW_MAX_DISTANCE_M: f32 = 20000.0;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let texel = thread_id.xy;
    if (any(texel >= vec2<u32>(CLOUD_SHADOW_SIZE))) {
        return;
    }
    let towards = frame.cloud_shadow_direction;
    if (frame.cloud_shadow_enabled == 0u || towards.y <= 0.0) {
        textureStore(cloud_shadow_out, vec2<i32>(texel), vec4<f32>(1.0));
        return;
    }
    let ground = frame.cloud_shadow_origin + (vec2<f32>(texel) + 0.5) / f32(CLOUD_SHADOW_SIZE) * frame.cloud_shadow_extent;
    let bottom_m = frame.cloud_bottom * 1000.0;
    let top_m = bottom_m + frame.cloud_thickness * 1000.0;
    let enter = bottom_m / towards.y;
    let leave = min(top_m / towards.y, enter + CLOUD_SHADOW_MAX_DISTANCE_M);
    let step_length = (leave - enter) / f32(CLOUD_SHADOW_STEPS);
    var depth = 0.0;
    for (var index = 0u; index < CLOUD_SHADOW_STEPS; index++) {
        let distance = enter + step_length * (f32(index) + 0.5);
        let position = vec3<f32>(ground.x, 0.0, ground.y) + towards * distance;
        depth += cloud_extinction(cloud_density(position, cloud_layer_height(position.y * 0.001), true)) * step_length;
    }
    textureStore(cloud_shadow_out, vec2<i32>(texel), vec4<f32>(mix(1.0, exp(-depth), frame.cloud_shadow_strength)));
}
