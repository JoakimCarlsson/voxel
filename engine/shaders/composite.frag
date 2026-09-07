#version 450
#extension GL_GOOGLE_include_directive : require

#include "frame.glsl"
#include "sky.glsl"
#include "tonemap.glsl"

layout(location = 0) in vec2 clip_xy;
layout(location = 0) out vec4 out_color;

layout(set = 1, binding = 0, rgba32f) uniform readonly image2D gbuffer_position;
layout(set = 1, binding = 1, rgba16f) uniform readonly image2D gbuffer_albedo;
layout(set = 1, binding = 2, rg8) uniform readonly image2D gbuffer_material;
layout(set = 1, binding = 3, rgba16f) uniform readonly image2D irradiance_filtered;
layout(set = 1, binding = 4, rgba16f) uniform readonly image2D specular_filtered;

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
        const vec3 specular = imageLoad(specular_filtered, px).rgb;
        const float metallic = imageLoad(gbuffer_material, px).g;
        const vec3 diffuse_color = albedo.rgb * (1.0 - metallic);
        const vec3 specular_color = mix(vec3(0.04), albedo.rgb, metallic);
        const vec3 ambient = frame.ambient * irradiance.a;
        color = diffuse_color * (irradiance.rgb + ambient) +
                specular_color * (specular + ambient) + albedo.rgb * albedo.a;
    }
    color *= frame.exposure;
    if (frame.tonemapper == tonemapper_aces) {
        color = aces(color);
    }
    out_color = vec4(color, 1.0);
}
