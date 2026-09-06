#include "renderer/voxel_constants.hpp"

namespace voxel {

namespace {

[[nodiscard]] constexpr Vec3 to_vec3(Color color) noexcept {
    return Vec3{color.r, color.g, color.b};
}

} // namespace

FrameUniforms make_frame_uniforms(const RenderFrame& frame) noexcept {
    FrameUniforms uniforms{};
    uniforms.view_projection = identity();
    if (frame.camera) {
        const RenderCamera& camera = *frame.camera;
        uniforms.view_projection = camera.view_projection;
        uniforms.camera_position = camera.position;
        uniforms.z_near = camera.z_near;
        uniforms.camera_right = camera.right;
        uniforms.near_half_width = camera.near_half_extents.x;
        uniforms.camera_up = camera.up;
        uniforms.near_half_height = camera.near_half_extents.y;
        uniforms.camera_forward = camera.forward;
        uniforms.orthographic = camera.orthographic ? 1U : 0U;
    }
    uniforms.sun_direction = frame.sun.direction;
    uniforms.sun_energy = frame.sun.enabled ? frame.sun.energy : 0.0F;
    uniforms.sun_color = to_vec3(frame.sun.color);
    uniforms.ambient_energy = frame.environment.ambient_energy;
    uniforms.ambient_color = to_vec3(frame.environment.ambient);
    return uniforms;
}

GridPushConstants make_grid_push_constants(const VoxelGrid& grid) noexcept {
    const GridDims dims = grid.dims();
    GridPushConstants constants{};
    constants.grid_origin = grid.origin();
    constants.voxel_size = VoxelGrid::voxel_size_meters;
    constants.grid_dims = {dims.x, dims.y, dims.z};
    return constants;
}

} // namespace voxel
