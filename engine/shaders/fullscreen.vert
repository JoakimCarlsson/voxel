#version 450

layout(location = 0) out vec2 clip_xy;

void main() {
    const vec2 corner = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2);
    clip_xy = corner * 2.0 - 1.0;
    gl_Position = vec4(clip_xy, 0.0, 1.0);
}
