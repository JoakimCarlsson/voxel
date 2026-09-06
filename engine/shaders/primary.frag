#version 450
#extension GL_GOOGLE_include_directive : require

#include "frame.glsl"
#include "trace.glsl"

layout(location = 0) in vec2 clip_xy;
layout(location = 0) out vec4 out_position;
layout(location = 1) out vec4 out_albedo;

void main() {
    vec3 origin;
    vec3 direction;
    camera_ray(vec2(clip_xy.x, -clip_xy.y), origin, direction);

    Hit hit;
    if (!trace_closest(origin, direction, 1e6, hit)) {
        out_position = vec4(0.0);
        out_albedo = vec4(0.0);
        gl_FragDepth = 0.0;
        return;
    }

    const vec3 position = origin + direction * hit.t;
    const vec4 clip = frame.view_projection * vec4(position, 1.0);
    gl_FragDepth = clamp(clip.z / clip.w, 0.0, 1.0);
    out_position = vec4(position, hit.t);
    const vec4 color = palettes[grids[hit.grid].palette_offset + hit.material];
    out_albedo = vec4(color.rgb, encode_surface(hit.grid, hit.face));
}
