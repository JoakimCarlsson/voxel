#include "core/math_bridge.hpp"

#include <array>
#include <voxel/projection.hpp>

namespace voxel {

Projection Projection::perspective(float fov_y_degrees, float aspect,
                                   ClipRange clip) noexcept {
    Mat4 m{};
    voxel_projection_perspective(fov_y_degrees, aspect, clip.z_near, clip.z_far,
                                 m.m.data());
    return from_matrix(m);
}

Projection Projection::orthographic(float size, float aspect,
                                    ClipRange clip) noexcept {
    Mat4 m{};
    voxel_projection_orthographic(size, aspect, clip.z_near, clip.z_far,
                                  m.m.data());
    return from_matrix(m);
}

bool Projection::is_orthographic() const noexcept {
    return voxel_projection_is_orthographic(matrix_.m.data()) != 0;
}

float Projection::z_near() const noexcept {
    return voxel_projection_z_near(matrix_.m.data());
}

float Projection::z_far() const noexcept {
    return voxel_projection_z_far(matrix_.m.data());
}

float Projection::aspect() const noexcept {
    return voxel_projection_aspect(matrix_.m.data());
}

float Projection::fov_y_degrees() const noexcept {
    return voxel_projection_fov_y_degrees(matrix_.m.data());
}

Vec2 Projection::viewport_half_extents() const noexcept {
    std::array<float, 2> extents{};
    voxel_projection_half_extents(matrix_.m.data(), extents.data());
    return {extents[0], extents[1]};
}

Vec3 Projection::xform(Vec3 view_point) const noexcept {
    return transform_point(matrix_, view_point);
}

Projection Projection::inverse() const noexcept {
    return from_matrix(voxel::inverse(matrix_));
}

} // namespace voxel
