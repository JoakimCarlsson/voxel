#version 450
#extension GL_GOOGLE_include_directive : require

#include "frame.glsl"
#include "trace.glsl"

layout(location = 0) flat in uint grid_index;
layout(location = 0) out vec4 out_position;
layout(location = 1) out vec4 out_albedo;
layout(location = 2) out uint out_surface;
layout(location = 3) out vec2 out_material;

void main() {
    const vec2 ndc =
        (gl_FragCoord.xy / vec2(frame.extent)) * 2.0 - 1.0;
    vec3 origin;
    vec3 direction;
    camera_ray(vec2(ndc.x, -ndc.y), origin, direction);

    Hit hit;
    hit.t = 1e6;
    hit.grid = grid_index;
    hit.material = 0u;
    hit.face = 0u;
    if (!trace_grid(grid_index, origin, direction, 1e6, hit)) {
        discard;
    }

    const vec3 position = origin + direction * hit.t;
    const vec4 clip = frame.view_projection * vec4(position, 1.0);
    gl_FragDepth = clamp(clip.z / clip.w, 0.0, 1.0);
    out_position = vec4(position, hit.t);
    const uint palette_offset = grids[grid_index].palette_offset;
    out_albedo = palette_color(palette_offset, hit.material);
    out_material = palette_surface(palette_offset, hit.material).rg;
    out_surface = encode_surface(grid_index, hit.face);
}
