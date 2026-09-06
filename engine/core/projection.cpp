#include <cmath>
#include <voxel/projection.hpp>

namespace voxel {

Projection Projection::perspective(float fov_y_degrees, float aspect,
                                   ClipRange clip) noexcept {
    const float tan_half_fov = std::tan(radians(fov_y_degrees) * 0.5F);
    const float depth = clip.z_far - clip.z_near;
    Mat4 m{};
    m.m[0] = 1.0F / (std::tan(radians(fov_y_degrees) * 0.5F) * aspect);
    m.m[5] = 1.0F / tan_half_fov;
    m.m[10] = -(clip.z_far + clip.z_near) / depth;
    m.m[11] = -1.0F;
    m.m[14] = -2.0F * clip.z_far * clip.z_near / depth;
    return from_matrix(m);
}

Projection Projection::orthographic(float size, float aspect,
                                    ClipRange clip) noexcept {
    const float half_height = size * 0.5F;
    const float half_width = size * aspect * 0.5F;
    const float depth = clip.z_far - clip.z_near;
    Mat4 m{};
    m.m[0] = 1.0F / half_width;
    m.m[5] = 1.0F / half_height;
    m.m[10] = -2.0F / depth;
    m.m[14] = -(clip.z_far + clip.z_near) / depth;
    m.m[15] = 1.0F;
    return from_matrix(m);
}

bool Projection::is_orthographic() const noexcept {
    return matrix_.m[11] == 0.0F;
}

float Projection::z_near() const noexcept {
    if (is_orthographic()) {
        return (matrix_.m[14] + 1.0F) / matrix_.m[10];
    }
    return matrix_.m[14] / (matrix_.m[10] - 1.0F);
}

float Projection::z_far() const noexcept {
    if (is_orthographic()) {
        return (matrix_.m[14] - 1.0F) / matrix_.m[10];
    }
    return matrix_.m[14] / (matrix_.m[10] + 1.0F);
}

float Projection::aspect() const noexcept {
    return matrix_.m[5] / matrix_.m[0];
}

float Projection::fov_y_degrees() const noexcept {
    if (is_orthographic()) {
        return 0.0F;
    }
    return degrees(2.0F * std::atan(1.0F / matrix_.m[5]));
}

Vec2 Projection::viewport_half_extents() const noexcept {
    if (is_orthographic()) {
        return {1.0F / matrix_.m[0], 1.0F / matrix_.m[5]};
    }
    const float near = z_near();
    return {near / matrix_.m[0], near / matrix_.m[5]};
}

Vec3 Projection::xform(Vec3 view_point) const noexcept {
    return transform_point(matrix_, view_point);
}

Projection Projection::inverse() const noexcept {
    return from_matrix(voxel::inverse(matrix_));
}

} // namespace voxel
