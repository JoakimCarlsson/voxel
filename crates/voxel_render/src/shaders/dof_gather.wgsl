// Depth of field, second step: gathers a golden angle spiral of taps whose
// blur reaches the pixel, so the near field spreads over what lies behind it
// and the far field never bleeds over what is in focus. Needs frame.wgsl,
// noise.wgsl and post.wgsl.

@group(1) @binding(0) var dof_input: texture_2d<f32>;
@group(1) @binding(1) var post_color: texture_storage_2d<rgba16float, write>;

const RADIUS_STEP: f32 = 0.5;
const RIM: array<vec2<f32>, 8> = array<vec2<f32>, 8>(
    vec2<f32>(0.7, 0.7), vec2<f32>(0.7, -0.7), vec2<f32>(-0.7, 0.7), vec2<f32>(-0.7, -0.7),
    vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0),
);

// The colour and blur radius nearest the pixel position `position`.
fn tap(position: vec2<f32>) -> vec4<f32> {
    let last = vec2<i32>(frame.extent) - 1;
    return textureLoad(dof_input, clamp(vec2<i32>(floor(position)), vec2<i32>(0), last), 0);
}

// Writes the blurred colour of a pixel.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let px = vec2<i32>(thread_id.xy);
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    let center = vec2<f32>(px) + 0.5;
    let own = tap(center);
    let blur = own.a;
    var size = abs(blur);
    for (var index = 0; index < 8; index++) {
        size = max(size, abs(tap(center + RIM[index] * post.max_radius).a));
    }
    size = min(size, post.max_radius);
    let noise = r2_lattice(thread_id.xy);
    var radius = RADIUS_STEP + noise.x * RADIUS_STEP;
    var angle = noise.y * 2.0 * PI;
    var color = own.rgb;
    var total = 1.0;
    while (radius < size) {
        radius += RADIUS_STEP / radius;
        let neighbour = tap(center + vec2<f32>(cos(angle), sin(angle)) * radius);
        var sample_blur = neighbour.a;
        if (sample_blur > blur) {
            sample_blur = min(abs(sample_blur), abs(blur * 2.0));
        }
        let reach = smoothstep(radius - 0.5, radius + 0.5, min(abs(sample_blur), post.max_radius));
        color += mix(color / total, neighbour.rgb, reach);
        total += 1.0;
        angle += GOLDEN_ANGLE;
    }
    textureStore(post_color, px, vec4<f32>(color / total, 1.0));
}
