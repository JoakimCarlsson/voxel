#version 450
#extension GL_GOOGLE_include_directive : require

#include "frame.glsl"

layout(location = 0) flat out uint grid_index;

const uint box_indices[36] = uint[36](
    0u, 2u, 1u, 1u, 2u, 3u,
    4u, 5u, 6u, 5u, 7u, 6u,
    0u, 1u, 4u, 1u, 5u, 4u,
    2u, 6u, 3u, 3u, 6u, 7u,
    0u, 4u, 2u, 2u, 4u, 6u,
    1u, 3u, 5u, 3u, 7u, 5u);

void main() {
    grid_index = uint(gl_InstanceIndex);
    const GridRecord rec = grids[grid_index];
    const uint corner = box_indices[gl_VertexIndex];
    const vec3 unit = vec3(float(corner & 1u), float((corner >> 1u) & 1u),
                           float((corner >> 2u) & 1u));
    const vec3 local = unit * vec3(rec.dims) * frame.voxel_size;
    const vec3 world = rec.origin + grid_to_world(rec, local);
    gl_Position = frame.view_projection * vec4(world, 1.0);
}
