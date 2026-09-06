#version 450
#extension GL_GOOGLE_include_directive : require

#include "frame.glsl"
#include "sky.glsl"
#include "tonemap.glsl"

layout(location = 0) in vec2 clip_xy;
layout(location = 0) out vec4 out_color;

layout(set = 1, binding = 0, rgba32f) uniform readonly image2D gbuffer_position;
layout(set = 1, binding = 1, rgba16f) uniform readonly image2D gbuffer_albedo;
layout(set = 1, binding = 2, rgba16f) uniform readonly image2D irradiance_filtered;

void main() {
    const ivec2 px = ivec2(gl_FragCoord.xy);
    const vec4 position = imageLoad(gbuffer_position, px);
    vec3 color;
    if (position.w <= 0.0) {
        vec3 origin;
        vec3 direction;
        camera_ray(vec2(clip_xy.x, -clip_xy.y), origin, direction);
        color = frame.background_mode == background_sky ? sky(direction)
                                                        : frame.background_color;
    } else {
        const vec4 albedo = imageLoad(gbuffer_albedo, px);
        const vec4 irradiance = imageLoad(irradiance_filtered, px);
        color = albedo.rgb * (irradiance.rgb + frame.ambient * irradiance.a);
    }
    color *= frame.exposure;
    if (frame.tonemapper == tonemapper_aces) {
        color = aces(color);
    }
    out_color = vec4(color, 1.0);
}
