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
    @location(5) radii: vec4<f32>,
    @location(6) stroke: f32,
    @location(7) border_color: vec4<f32>,
    @location(8) mode: u32,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) local: vec2<f32>,
    @location(3) rect_half: vec2<f32>,
    @location(4) @interpolate(flat) radii: vec4<f32>,
    @location(5) @interpolate(flat) stroke: f32,
    @location(6) @interpolate(flat) border_color: vec4<f32>,
    @location(7) @interpolate(flat) mode: u32,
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
    output.radii = input.radii;
    output.stroke = input.stroke;
    output.border_color = input.border_color;
    output.mode = input.mode;
    return output;
}

// The radius of the corner nearest a point, the radii running top left, top
// right, bottom right, bottom left.
fn corner_radius(local: vec2<f32>, radii: vec4<f32>) -> f32 {
    let top = select(radii.x, radii.y, local.x > 0.0);
    let bottom = select(radii.w, radii.z, local.x > 0.0);
    return select(top, bottom, local.y > 0.0);
}

fn rounded_box(local: vec2<f32>, half_extent: vec2<f32>, radius: f32) -> f32 {
    let inner = max(half_extent - vec2<f32>(radius), vec2<f32>(0.0));
    let outside = abs(local) - inner;
    return length(max(outside, vec2<f32>(0.0))) + min(max(outside.x, outside.y), 0.0) - radius;
}

@fragment
fn fragment(input: VertexOut) -> @location(0) vec4<f32> {
    var tint = input.color;
    let radius = min(corner_radius(input.local, input.radii), min(input.rect_half.x, input.rect_half.y));
    let distance = rounded_box(input.local, input.rect_half, radius);
    let width = max(fwidth(distance), 0.0001);
    let texel = textureSample(atlas, atlas_sampler, input.uv);

    if input.mode == 1u {
        let outer = saturate(0.5 - distance / width);
        if input.stroke > 0.0 {
            let inner = saturate(0.5 - (distance + input.stroke) / width);
            let ring = max(outer - inner, 0.0);
            let fill_alpha = tint.a * inner;
            let border_alpha = input.border_color.a * ring;
            let alpha = fill_alpha + border_alpha;
            if alpha <= 0.0 {
                discard;
            }
            let premultiplied = tint.rgb * fill_alpha + input.border_color.rgb * border_alpha;
            return vec4<f32>(premultiplied, alpha);
        }
        tint.a = tint.a * outer;
    } else if input.mode == 2u {
        var coverage = saturate(0.5 - distance / width);
        let stroke = max(input.stroke, 1.0);
        let inner = distance + stroke;
        coverage = saturate(coverage - saturate(0.5 - inner / width));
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
