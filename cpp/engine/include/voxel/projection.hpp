#pragma once

#include <voxel/math.hpp>

namespace voxel {

/** @brief A projection matrix with queries recovered from its entries. */
class Projection final {
  public:
    /** @brief Creates the identity projection. */
    constexpr Projection() noexcept : matrix_{identity()} {}

    /**
     * @brief Builds a perspective projection.
     * @param fov_y_degrees Vertical field of view in degrees.
     * @param aspect Width divided by height.
     * @param clip Near and far planes.
     */
    [[nodiscard]] static Projection
    perspective(float fov_y_degrees, float aspect, ClipRange clip) noexcept;
    /**
     * @brief Builds an orthographic projection.
     * @param size Full height of the view volume.
     * @param aspect Width divided by height.
     * @param clip Near and far planes.
     */
    [[nodiscard]] static Projection orthographic(float size, float aspect,
                                                 ClipRange clip) noexcept;
    /** @brief Wraps an existing matrix without validating it. */
    [[nodiscard]] static constexpr Projection
    from_matrix(const Mat4& matrix) noexcept {
        Projection projection;
        projection.matrix_ = matrix;
        return projection;
    }

    /** @return The underlying matrix. */
    [[nodiscard]] const Mat4& matrix() const noexcept {
        return matrix_;
    }
    /** @return True when the projection has no perspective divide. */
    [[nodiscard]] bool is_orthographic() const noexcept;
    /** @return The near plane distance. */
    [[nodiscard]] float z_near() const noexcept;
    /** @return The far plane distance. */
    [[nodiscard]] float z_far() const noexcept;
    /** @return Width divided by height. */
    [[nodiscard]] float aspect() const noexcept;
    /** @return The vertical field of view in degrees, 0 when orthographic. */
    [[nodiscard]] float fov_y_degrees() const noexcept;
    /** @return Half the width and height of the view volume at the near plane.
     */
    [[nodiscard]] Vec2 viewport_half_extents() const noexcept;
    /** @brief Transforms a view-space point to clip space with the perspective
     * divide applied. */
    [[nodiscard]] Vec3 xform(Vec3 view_point) const noexcept;
    /** @return The projection whose matrix is the inverse of this one. */
    [[nodiscard]] Projection inverse() const noexcept;

    /** @return The projection whose matrix is the product of both matrices. */
    [[nodiscard]] friend Projection operator*(const Projection& a,
                                              const Projection& b) noexcept {
        return from_matrix(a.matrix_ * b.matrix_);
    }

  private:
    Mat4 matrix_;
};

} // namespace voxel
