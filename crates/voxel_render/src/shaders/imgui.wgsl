struct Screen {
    scale: vec2<f32>,
    translate: vec2<f32>,
}

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;
@group(1) @binding(0) var<uniform> screen: Screen;

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
}

@vertex
fn vertex(input: VertexIn) -> VertexOut {
    var output: VertexOut;
    output.color = input.color;
    output.uv = input.uv;
    output.position = vec4<f32>(input.position * screen.scale + screen.translate, 0.0, 1.0);
    return output;
}

@fragment
fn fragment(input: VertexOut) -> @location(0) vec4<f32> {
    return input.color * textureSample(image, image_sampler, input.uv);
}
