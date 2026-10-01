#pragma once

#include <cstdint>
#include <optional>
#include <voxel/math.hpp>
#include <voxel/projection.hpp>

namespace voxel {

/** @brief Perspective or orthographic projection. */
enum class ProjectionMode : std::uint8_t { Perspective, Orthographic };
/** @brief Which screen axis keeps its field of view as the aspect changes. */
enum class KeepAspect : std::uint8_t { Width, Height };

/** @brief A view point with projection settings. */
class Camera final {
  public:
    /**
     * @brief Switches to a perspective projection.
     * @param fov_y_degrees Vertical field of view.
     * @param clip Near and far planes.
     */
    void set_perspective(float fov_y_degrees, ClipRange clip) noexcept;
    /**
     * @brief Switches to an orthographic projection.
     * @param size Vertical extent in meters.
     * @param clip Near and far planes.
     */
    void set_orthographic(float size, ClipRange clip) noexcept;

    /**
     * @brief Sets the projection mode.
     * @param mode Projection mode.
     */
    void set_projection_mode(ProjectionMode mode) noexcept {
        mode_ = mode;
    }
    /**
     * @brief Returns the projection mode.
     * @return Projection mode.
     */
    [[nodiscard]] ProjectionMode projection_mode() const noexcept {
        return mode_;
    }

    /**
     * @brief Sets the vertical field of view.
     * @param fov_y_degrees Field of view in degrees.
     */
    void set_fov_degrees(float fov_y_degrees) noexcept;
    /**
     * @brief Returns the vertical field of view.
     * @return Degrees.
     */
    [[nodiscard]] float fov_degrees() const noexcept {
        return fov_degrees_;
    }

    /**
     * @brief Sets the orthographic size.
     * @param size Vertical extent in meters.
     */
    void set_size(float size) noexcept;
    /**
     * @brief Returns the orthographic size.
     * @return Meters.
     */
    [[nodiscard]] float size() const noexcept {
        return size_;
    }

    /**
     * @brief Sets the near and far planes.
     * @param clip Clip range.
     */
    void set_clip_range(ClipRange clip) noexcept;
    /**
     * @brief Returns the near and far planes.
     * @return Clip range.
     */
    [[nodiscard]] ClipRange clip_range() const noexcept {
        return clip_;
    }
    /**
     * @brief Sets the near plane.
     * @param z_near Distance in meters.
     */
    void set_z_near(float z_near) noexcept;
    /**
     * @brief Returns the near plane.
     * @return Distance in meters.
     */
    [[nodiscard]] float z_near() const noexcept {
        return clip_.z_near;
    }
    /**
     * @brief Sets the far plane.
     * @param z_far Distance in meters.
     */
    void set_z_far(float z_far) noexcept;
    /**
     * @brief Returns the far plane.
     * @return Distance in meters.
     */
    [[nodiscard]] float z_far() const noexcept {
        return clip_.z_far;
    }

    /**
     * @brief Sets which axis keeps its field of view.
     * @param keep_aspect Axis to keep.
     */
    void set_keep_aspect(KeepAspect keep_aspect) noexcept {
        keep_aspect_ = keep_aspect;
    }
    /**
     * @brief Returns which axis keeps its field of view.
     * @return The kept axis.
     */
    [[nodiscard]] KeepAspect keep_aspect() const noexcept {
        return keep_aspect_;
    }

    /**
     * @brief Sets the horizontal frustum offset.
     * @param meters Offset in meters.
     */
    void set_h_offset(float meters) noexcept {
        h_offset_ = meters;
    }
    /**
     * @brief Returns the horizontal frustum offset.
     * @return Meters.
     */
    [[nodiscard]] float h_offset() const noexcept {
        return h_offset_;
    }
    /**
     * @brief Sets the vertical frustum offset.
     * @param meters Offset in meters.
     */
    void set_v_offset(float meters) noexcept {
        v_offset_ = meters;
    }
    /**
     * @brief Returns the vertical frustum offset.
     * @return Meters.
     */
    [[nodiscard]] float v_offset() const noexcept {
        return v_offset_;
    }

    /**
     * @brief Sets the camera transform.
     * @param transform World transform.
     */
    void set_transform(const Transform& transform) noexcept {
        transform_ = transform;
    }
    /**
     * @brief Returns the camera transform.
     * @return World transform.
     */
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    /**
     * @brief Sets the camera position.
     * @param position World position.
     */
    void set_position(Vec3 position) noexcept {
        transform_.origin = position;
    }
    /**
     * @brief Returns the camera position.
     * @return World position.
     */
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }
    /**
     * @brief Turns the camera toward a point.
     * @param target Point to face.
     * @param up Up direction.
     */
    void look_at(Vec3 target, Vec3 up = world_up) noexcept;
    /**
     * @brief Moves the camera and turns it toward a point.
     * @param position New position.
     * @param target Point to face.
     * @param up Up direction.
     */
    void look_at_from(Vec3 position, Vec3 target, Vec3 up = world_up) noexcept;
    /**
     * @brief Returns the forward direction.
     * @return Unit vector the camera looks along.
     */
    [[nodiscard]] Vec3 forward() const noexcept {
        return -transform_.basis.z;
    }
    /**
     * @brief Returns the right direction.
     * @return Unit vector.
     */
    [[nodiscard]] Vec3 right() const noexcept {
        return transform_.basis.x;
    }
    /**
     * @brief Returns the up direction.
     * @return Unit vector.
     */
    [[nodiscard]] Vec3 up() const noexcept {
        return transform_.basis.y;
    }

    /**
     * @brief Returns the transform with the frustum offsets applied.
     * @return Transform used for the view.
     */
    [[nodiscard]] Transform camera_transform() const noexcept;
    /**
     * @brief Builds the view matrix.
     * @return World to view matrix.
     */
    [[nodiscard]] Mat4 view_matrix() const noexcept;
    /**
     * @brief Builds the projection.
     * @param aspect Width over height.
     * @return The projection.
     */
    [[nodiscard]] Projection projection(float aspect) const noexcept;

    /**
     * @brief Computes the world origin of the ray through a screen point.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @return Ray origin.
     */
    [[nodiscard]] Vec3 project_ray_origin(Vec2 ndc,
                                          float aspect) const noexcept;
    /**
     * @brief Computes the world direction of the ray through a screen point.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @return Unit ray direction.
     */
    [[nodiscard]] Vec3 project_ray_normal(Vec2 ndc,
                                          float aspect) const noexcept;
    /**
     * @brief Computes the camera space direction of the ray through a screen
     * point.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @return Unit ray direction in camera space.
     */
    [[nodiscard]] Vec3 project_local_ray_normal(Vec2 ndc,
                                                float aspect) const noexcept;
    /**
     * @brief Projects a world point to the screen.
     * @param world World position.
     * @param aspect Width over height.
     * @return Normalized device coordinates, or nothing when the point is
     * behind the camera.
     */
    [[nodiscard]] std::optional<Vec2>
    unproject_position(Vec3 world, float aspect) const noexcept;
    /**
     * @brief Unprojects a screen point to a world position at a depth.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @param z_depth Distance along the view axis.
     * @return World position.
     */
    [[nodiscard]] Vec3 project_position(Vec2 ndc, float aspect,
                                        float z_depth) const noexcept;
    /**
     * @brief Tells whether a point is behind the camera.
     * @param world World position.
     * @return True when behind.
     */
    [[nodiscard]] bool is_position_behind(Vec3 world) const noexcept;

  private:
    ProjectionMode mode_{ProjectionMode::Perspective};
    float fov_degrees_{75.0F};
    float size_{1.0F};
    ClipRange clip_{};
    KeepAspect keep_aspect_{KeepAspect::Height};
    float h_offset_{};
    float v_offset_{};
    Transform transform_{};
};

} // namespace voxel
