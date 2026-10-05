#pragma once

#include <cstdint>
#include <optional>
#include <voxel/math.hpp>
#include <voxel/projection.hpp>
#include <voxel/scene_native.hpp>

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
    void set_perspective(float fov_y_degrees, ClipRange clip) noexcept {
        mode_ = ProjectionMode::Perspective;
        set_fov_degrees(fov_y_degrees);
        set_clip_range(clip);
    }
    /**
     * @brief Switches to an orthographic projection.
     * @param size Vertical extent in meters.
     * @param clip Near and far planes.
     */
    void set_orthographic(float size, ClipRange clip) noexcept {
        mode_ = ProjectionMode::Orthographic;
        set_size(size);
        set_clip_range(clip);
    }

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
    void set_fov_degrees(float fov_y_degrees) noexcept {
        fov_degrees_ = voxel_camera_clamp_fov(fov_y_degrees);
    }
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
    void set_size(float size) noexcept {
        size_ = voxel_camera_clamp_size(size);
    }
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
    void set_clip_range(ClipRange clip) noexcept {
        float clamped[2]{};
        voxel_camera_clamp_clip(clip.z_near, clip.z_far, clamped);
        clip_.z_near = clamped[0];
        clip_.z_far = clamped[1];
    }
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
    void set_z_near(float z_near) noexcept {
        set_clip_range(ClipRange{z_near, clip_.z_far});
    }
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
    void set_z_far(float z_far) noexcept {
        set_clip_range(ClipRange{clip_.z_near, z_far});
    }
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
    void look_at(Vec3 target, Vec3 up = world_up) noexcept {
        voxel_looking_at(transform_.origin, target, up, &transform_);
    }
    /**
     * @brief Moves the camera and turns it toward a point.
     * @param position New position.
     * @param target Point to face.
     * @param up Up direction.
     */
    void look_at_from(Vec3 position, Vec3 target, Vec3 up = world_up) noexcept {
        voxel_looking_at(position, target, up, &transform_);
    }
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
    [[nodiscard]] Transform camera_transform() const noexcept {
        Transform result{};
        const detail::CameraParams params = native();
        voxel_camera_transform(&params, &result);
        return result;
    }
    /**
     * @brief Builds the view matrix.
     * @return World to view matrix.
     */
    [[nodiscard]] Mat4 view_matrix() const noexcept {
        Mat4 result{};
        const detail::CameraParams params = native();
        voxel_camera_view(&params, result.m.data());
        return result;
    }
    /**
     * @brief Builds the projection.
     * @param aspect Width over height.
     * @return The projection.
     */
    [[nodiscard]] Projection projection(float aspect) const noexcept {
        Mat4 matrix{};
        const detail::CameraParams params = native();
        voxel_camera_projection(&params, aspect, matrix.m.data());
        return Projection::from_matrix(matrix);
    }

    /**
     * @brief Computes the world origin of the ray through a screen point.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @return Ray origin.
     */
    [[nodiscard]] Vec3 project_ray_origin(Vec2 ndc,
                                          float aspect) const noexcept {
        Vec3 result{};
        const detail::CameraParams params = native();
        const float point[2]{ndc.x, ndc.y};
        voxel_camera_ray_origin(&params, point, aspect, &result);
        return result;
    }
    /**
     * @brief Computes the world direction of the ray through a screen point.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @return Unit ray direction.
     */
    [[nodiscard]] Vec3 project_ray_normal(Vec2 ndc,
                                          float aspect) const noexcept {
        return ray_normal(ndc, aspect, 0U);
    }
    /**
     * @brief Computes the camera space direction of the ray through a screen
     * point.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @return Unit ray direction in camera space.
     */
    [[nodiscard]] Vec3 project_local_ray_normal(Vec2 ndc,
                                                float aspect) const noexcept {
        return ray_normal(ndc, aspect, 1U);
    }
    /**
     * @brief Projects a world point to the screen.
     * @param world World position.
     * @param aspect Width over height.
     * @return Normalized device coordinates, or nothing when the point is
     * behind the camera.
     */
    [[nodiscard]] std::optional<Vec2>
    unproject_position(Vec3 world, float aspect) const noexcept {
        float screen[2]{};
        const detail::CameraParams params = native();
        if (voxel_camera_unproject(&params, world, aspect, screen) == 0U) {
            return std::nullopt;
        }
        return Vec2{screen[0], screen[1]};
    }
    /**
     * @brief Unprojects a screen point to a world position at a depth.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @param z_depth Distance along the view axis.
     * @return World position.
     */
    [[nodiscard]] Vec3 project_position(Vec2 ndc, float aspect,
                                        float z_depth) const noexcept {
        Vec3 result{};
        const detail::CameraParams params = native();
        const float point[2]{ndc.x, ndc.y};
        voxel_camera_project_position(&params, point, aspect, z_depth, &result);
        return result;
    }
    /**
     * @brief Tells whether a point is behind the camera.
     * @param world World position.
     * @return True when behind.
     */
    [[nodiscard]] bool is_position_behind(Vec3 world) const noexcept {
        const detail::CameraParams params = native();
        return voxel_camera_is_behind(&params, world) != 0U;
    }

  private:
    /**
     * @brief Describes the camera for the Rust geometry.
     * @return The settings of the camera.
     */
    [[nodiscard]] detail::CameraParams native() const noexcept {
        return detail::CameraParams{transform_,
                                    mode_ == ProjectionMode::Orthographic ? 1U
                                                                          : 0U,
                                    fov_degrees_,
                                    size_,
                                    clip_.z_near,
                                    clip_.z_far,
                                    keep_aspect_ == KeepAspect::Width ? 1U : 0U,
                                    h_offset_,
                                    v_offset_};
    }
    /**
     * @brief Computes the direction of the ray through a screen point.
     * @param ndc Normalized device coordinates.
     * @param aspect Width over height.
     * @param local Nonzero for camera space, zero for world space.
     * @return Unit ray direction.
     */
    [[nodiscard]] Vec3 ray_normal(Vec2 ndc, float aspect,
                                  std::uint32_t local) const noexcept {
        Vec3 result{};
        const detail::CameraParams params = native();
        const float point[2]{ndc.x, ndc.y};
        voxel_camera_ray_normal(&params, point, aspect, local, &result);
        return result;
    }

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
