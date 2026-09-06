#pragma once

#include <cstdint>
#include <optional>
#include <voxel/math.hpp>
#include <voxel/projection.hpp>

namespace voxel {

enum class ProjectionMode : std::uint8_t { Perspective, Orthographic };
enum class KeepAspect : std::uint8_t { Width, Height };

class Camera final {
  public:
    void set_perspective(float fov_y_degrees, ClipRange clip) noexcept;
    void set_orthographic(float size, ClipRange clip) noexcept;

    void set_projection_mode(ProjectionMode mode) noexcept {
        mode_ = mode;
    }
    [[nodiscard]] ProjectionMode projection_mode() const noexcept {
        return mode_;
    }

    void set_fov_degrees(float fov_y_degrees) noexcept;
    [[nodiscard]] float fov_degrees() const noexcept {
        return fov_degrees_;
    }

    void set_size(float size) noexcept;
    [[nodiscard]] float size() const noexcept {
        return size_;
    }

    void set_clip_range(ClipRange clip) noexcept;
    [[nodiscard]] ClipRange clip_range() const noexcept {
        return clip_;
    }
    void set_z_near(float z_near) noexcept;
    [[nodiscard]] float z_near() const noexcept {
        return clip_.z_near;
    }
    void set_z_far(float z_far) noexcept;
    [[nodiscard]] float z_far() const noexcept {
        return clip_.z_far;
    }

    void set_keep_aspect(KeepAspect keep_aspect) noexcept {
        keep_aspect_ = keep_aspect;
    }
    [[nodiscard]] KeepAspect keep_aspect() const noexcept {
        return keep_aspect_;
    }

    void set_h_offset(float meters) noexcept {
        h_offset_ = meters;
    }
    [[nodiscard]] float h_offset() const noexcept {
        return h_offset_;
    }
    void set_v_offset(float meters) noexcept {
        v_offset_ = meters;
    }
    [[nodiscard]] float v_offset() const noexcept {
        return v_offset_;
    }

    void set_transform(const Transform& transform) noexcept {
        transform_ = transform;
    }
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    void set_position(Vec3 position) noexcept {
        transform_.origin = position;
    }
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }
    void look_at(Vec3 target, Vec3 up = world_up) noexcept;
    void look_at_from(Vec3 position, Vec3 target, Vec3 up = world_up) noexcept;
    [[nodiscard]] Vec3 forward() const noexcept {
        return -transform_.basis.z;
    }
    [[nodiscard]] Vec3 right() const noexcept {
        return transform_.basis.x;
    }
    [[nodiscard]] Vec3 up() const noexcept {
        return transform_.basis.y;
    }

    [[nodiscard]] Transform camera_transform() const noexcept;
    [[nodiscard]] Mat4 view_matrix() const noexcept;
    [[nodiscard]] Projection projection(float aspect) const noexcept;

    [[nodiscard]] Vec3 project_ray_origin(Vec2 ndc,
                                          float aspect) const noexcept;
    [[nodiscard]] Vec3 project_ray_normal(Vec2 ndc,
                                          float aspect) const noexcept;
    [[nodiscard]] Vec3 project_local_ray_normal(Vec2 ndc,
                                                float aspect) const noexcept;
    [[nodiscard]] std::optional<Vec2>
    unproject_position(Vec3 world, float aspect) const noexcept;
    [[nodiscard]] Vec3 project_position(Vec2 ndc, float aspect,
                                        float z_depth) const noexcept;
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
