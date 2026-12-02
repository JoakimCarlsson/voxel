// The final pass: adds bloom and the sharp particle layer, applies exposure,
// saturation, the colour balance, the tone curve and the gamma scale, in that
// order, dithers and encodes sRGB, into a rectangle of the target
// that it fills by sampling the image bilinearly when the sizes differ. Needs
// frame.wgsl, noise.wgsl, cover.wgsl, weather.wgsl and tonemap_curve.wgsl.

override ENCODE_SRGB: bool = true;

@group(1) @binding(0) var color_resolved: texture_2d<f32>;
@group(1) @binding(1) var bloom_color: texture_2d<f32>;
@group(1) @binding(2) var weather_layer: texture_2d<f32>;
@group(1) @binding(3) var<uniform> present: vec4<f32>;

// The fullscreen triangle.
@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((vertex_index << 1u) & 2u), f32(vertex_index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

// The bloom image bilinearly sampled at the render pixel `pixel`.
fn sample_bloom(pixel: vec2<i32>) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(bloom_color));
    let coordinate = (vec2<f32>(pixel) + 0.5) * (vec2<f32>(size) / vec2<f32>(frame.extent)) - 0.5;
    let base = vec2<i32>(floor(coordinate));
    let fraction = coordinate - vec2<f32>(base);
    let last = size - 1;
    let a = textureLoad(bloom_color, clamp(base, vec2<i32>(0), last), 0).rgb;
    let b = textureLoad(bloom_color, clamp(base + vec2<i32>(1, 0), vec2<i32>(0), last), 0).rgb;
    let c = textureLoad(bloom_color, clamp(base + vec2<i32>(0, 1), vec2<i32>(0), last), 0).rgb;
    let d = textureLoad(bloom_color, clamp(base + vec2<i32>(1, 1), vec2<i32>(0), last), 0).rgb;
    return mix(mix(a, b, fraction.x), mix(c, d, fraction.x), fraction.y);
}

// The tone mapped colour of the pixel `px` of the rendered image.
fn shade(px: vec2<i32>) -> vec3<f32> {
    var color = textureLoad(color_resolved, px, 0).rgb;
    if (frame.bloom_enabled != 0u && frame.bloom_intensity > 0.0) {
        color += sample_bloom(px) * frame.bloom_intensity;
    }
    if ((frame.weather_flags & WEATHER_FLAG_SHARP) != 0u) {
        let layer = textureLoad(weather_layer, px, 0);
        color = color * layer.a + layer.rgb;
    }
    color = max(color * frame.exposure, vec3<f32>(0.0));
    let grey = dot(color, vec3<f32>(0.3, 0.5, 0.2));
    color = max(mix(vec3<f32>(grey), color, frame.saturation), vec3<f32>(0.0)) * frame.color_balance;
    if (frame.tonemapper == TONEMAPPER_ACES) {
        color = aces_preserving_hue(color);
    } else if (frame.tonemapper == TONEMAPPER_EXPONENTIAL) {
        color = exponential_curve(color);
    }
    color = pow(color, vec3<f32>(frame.gamma_power));
    let step_size = max(0.0089 * pow(max(color, vec3<f32>(1e-4)), vec3<f32>(0.583)), vec3<f32>(0.0003));
    let dither = weather_unit3(vec3<i32>(px, i32(frame.frame_index & 7u)), 7u) - 0.5;
    return max(color + step_size * dither, vec3<f32>(0.0));
}

// Encodes a colour for the target when it is not sRGB itself.
fn encode(color: vec3<f32>) -> vec4<f32> {
    if (ENCODE_SRGB) {
        return vec4<f32>(srgb_encode(color), 1.0);
    }
    return vec4<f32>(color, 1.0);
}

// The tone mapped colour of the target pixel, sampled bilinearly from the render image when the rectangle differs from it.
@fragment
fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32> {
    let one_to_one = all(present.zw == vec2<f32>(frame.extent)) && all(present.xy == vec2<f32>(0.0));
    if (one_to_one) {
        return encode(shade(vec2<i32>(frag_coord.xy)));
    }
    let unit = (frag_coord.xy - present.xy) / present.zw;
    let coordinate = unit * vec2<f32>(frame.extent) - 0.5;
    let base = vec2<i32>(floor(coordinate));
    let fraction = coordinate - vec2<f32>(base);
    let last = vec2<i32>(frame.extent) - 1;
    let a = shade(clamp(base, vec2<i32>(0), last));
    let b = shade(clamp(base + vec2<i32>(1, 0), vec2<i32>(0), last));
    let c = shade(clamp(base + vec2<i32>(0, 1), vec2<i32>(0), last));
    let d = shade(clamp(base + vec2<i32>(1, 1), vec2<i32>(0), last));
    return encode(mix(mix(a, b, fraction.x), mix(c, d, fraction.x), fraction.y));
}
