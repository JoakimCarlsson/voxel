struct Screen {
    scale: vec2<f32>,
    translate: vec2<f32>,
}

@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var atlas_sampler: sampler;
@group(1) @binding(0) var<uniform> screen: Screen;

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) rect_center: vec2<f32>,
    @location(3) rect_half: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) shape: vec2<f32>,
    @location(6) mode: u32,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) local: vec2<f32>,
    @location(3) rect_half: vec2<f32>,
    @location(4) shape: vec2<f32>,
    @location(5) @interpolate(flat) mode: u32,
}

@vertex
fn vertex(input: VertexIn) -> VertexOut {
    var output: VertexOut;
    let clip = input.position * screen.scale + screen.translate;
    output.position = vec4<f32>(clip, 0.0, 1.0);
    output.uv = input.uv;
    output.color = input.color;
    output.local = input.position - input.rect_center;
    output.rect_half = input.rect_half;
    output.shape = input.shape;
    output.mode = input.mode;
    return output;
}

fn rounded_box(local: vec2<f32>, half_extent: vec2<f32>, radius: f32) -> f32 {
    let inner = max(half_extent - vec2<f32>(radius), vec2<f32>(0.0));
    let outside = abs(local) - inner;
    return length(max(outside, vec2<f32>(0.0))) + min(max(outside.x, outside.y), 0.0) - radius;
}

@fragment
fn fragment(input: VertexOut) -> @location(0) vec4<f32> {
    var tint = input.color;
    let radius = input.shape.x;
    let distance = rounded_box(input.local, input.rect_half, radius);
    let width = max(fwidth(distance), 0.0001);
    let texel = textureSample(atlas, atlas_sampler, input.uv);

    if input.mode == 1u || input.mode == 2u {
        var coverage = saturate(0.5 - distance / width);
        if input.mode == 2u {
            let stroke = max(input.shape.y, 1.0);
            let inner = distance + stroke;
            coverage = saturate(coverage - saturate(0.5 - inner / width));
        }
        tint.a = tint.a * coverage;
    } else if input.mode == 3u {
        tint.a = tint.a * texel.a;
    } else {
        tint = tint * texel;
    }

    if tint.a <= 0.0 {
        discard;
    }
    return vec4<f32>(tint.rgb * tint.a, tint.a);
}
