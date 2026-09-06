#pragma once

#include <voxel/math.hpp>

namespace voxel {

class Projection final {
  public:
    constexpr Projection() noexcept : matrix_{identity()} {}

    [[nodiscard]] static Projection
    perspective(float fov_y_degrees, float aspect, ClipRange clip) noexcept;
    [[nodiscard]] static Projection orthographic(float size, float aspect,
                                                 ClipRange clip) noexcept;
    [[nodiscard]] static constexpr Projection
    from_matrix(const Mat4& matrix) noexcept {
        Projection projection;
        projection.matrix_ = matrix;
        return projection;
    }

    [[nodiscard]] const Mat4& matrix() const noexcept {
        return matrix_;
    }
    [[nodiscard]] bool is_orthographic() const noexcept;
    [[nodiscard]] float z_near() const noexcept;
    [[nodiscard]] float z_far() const noexcept;
    [[nodiscard]] float aspect() const noexcept;
    [[nodiscard]] float fov_y_degrees() const noexcept;
    [[nodiscard]] Vec2 viewport_half_extents() const noexcept;
    [[nodiscard]] Vec3 xform(Vec3 view_point) const noexcept;
    [[nodiscard]] Projection inverse() const noexcept;

    [[nodiscard]] friend Projection operator*(const Projection& a,
                                              const Projection& b) noexcept {
        return from_matrix(a.matrix_ * b.matrix_);
    }

  private:
    Mat4 matrix_;
};

} // namespace voxel
