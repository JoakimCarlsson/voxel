// Debug lines drawn over the finished image: each segment is a quad a fixed
// number of pixels wide, clipped to the near plane, with soft edges, and
// hidden behind what the frame drew when it asks to be depth tested. Needs
// frame.wgsl.

struct Segment {
    start: vec3<f32>,
    width: f32,
    end: vec3<f32>,
    flags: u32,
    color: vec4<f32>,
}

@group(1) @binding(0) var<storage, read> segments: array<Segment>;
@group(1) @binding(1) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(2) var<uniform> present: vec4<f32>;

override DECODE_SRGB: bool = false;

const FLAG_DEPTH_TESTED: u32 = 1u;
const EDGE_PIXELS: f32 = 1.0;
const DEPTH_SLACK: f32 = 0.03;
const DEPTH_SLACK_RELATIVE: f32 = 0.003;

struct LineVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) world: vec3<f32>,
    @location(2) across: f32,
    @location(3) half_width: f32,
    @location(4) @interpolate(flat) flags: u32,
}

fn unjittered_clip(world: vec3<f32>) -> vec4<f32> {
    var clip = frame.view_projection * vec4<f32>(world, 1.0);
    clip.x -= frame.jitter.x * clip.w;
    clip.y += frame.jitter.y * clip.w;
    return clip;
}

// How far in front of the near plane a clip position lies; reversed Z puts the
// near plane at depth one, so this is negative behind it.
fn near_distance(clip: vec4<f32>) -> f32 {
    return clip.w - clip.z;
}

fn srgb_to_linear(color: vec3<f32>) -> vec3<f32> {
    return select(pow((color + 0.055) / 1.055, vec3<f32>(2.4)), color / 12.92, color <= vec3<f32>(0.04045));
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance: u32) -> LineVertex {
    let segment = segments[instance];
    let c0 = unjittered_clip(segment.start);
    let c1 = unjittered_clip(segment.end);
    var out: LineVertex;
    out.color = segment.color;
    out.flags = segment.flags;
    out.world = segment.start;
    out.across = 0.0;
    out.half_width = 0.0;
    out.position = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    let d0 = near_distance(c0);
    let d1 = near_distance(c1);
    if (d0 < 0.0 && d1 < 0.0) {
        return out;
    }
    var from_fraction = 0.0;
    var to_fraction = 1.0;
    if (d0 < 0.0) {
        from_fraction = d0 / (d0 - d1);
    } else if (d1 < 0.0) {
        to_fraction = d0 / (d0 - d1);
    }
    let p0 = mix(c0, c1, from_fraction);
    let p1 = mix(c0, c1, to_fraction);
    let half_size = 0.5 * present.zw;
    let pixel0 = p0.xy / p0.w * half_size;
    let pixel1 = p1.xy / p1.w * half_size;
    let delta = pixel1 - pixel0;
    var along = vec2<f32>(1.0, 0.0);
    if (dot(delta, delta) > 1e-6) {
        along = normalize(delta);
    }
    let across = vec2<f32>(-along.y, along.x);
    let half_width = 0.5 * segment.width;
    let reach = half_width + EDGE_PIXELS;
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, -1.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0),
    );
    let corner = corners[vertex_index];
    let clip = mix(p0, p1, corner.x);
    let cap = select(-along * reach, along * reach, corner.x > 0.5);
    let offset_pixels = cap + across * (corner.y * reach);
    out.position = vec4<f32>(clip.xy + offset_pixels / half_size * clip.w, clip.z, clip.w);
    out.world = mix(segment.start, segment.end, mix(from_fraction, to_fraction, corner.x));
    out.across = corner.y * reach;
    out.half_width = half_width;
    return out;
}

@fragment
fn fs_main(input: LineVertex) -> @location(0) vec4<f32> {
    let coverage = clamp(input.half_width + 0.5 - abs(input.across), 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }
    if ((input.flags & FLAG_DEPTH_TESTED) != 0u) {
        let source = vec2<i32>((input.position.xy - present.xy) / present.zw * vec2<f32>(frame.extent));
        let pixel = clamp(source, vec2<i32>(0), vec2<i32>(frame.extent) - 1);
        let surface = textureLoad(gbuffer_position, pixel, 0).w;
        let offset = input.world - frame.camera_position;
        let distance = select(length(offset), dot(offset, frame.camera_forward), frame.orthographic != 0u);
        if (surface > 0.0 && distance > surface + DEPTH_SLACK + DEPTH_SLACK_RELATIVE * surface) {
            discard;
        }
    }
    var color = input.color.rgb;
    if (DECODE_SRGB) {
        color = srgb_to_linear(color);
    }
    return vec4<f32>(color, input.color.a * coverage);
}
