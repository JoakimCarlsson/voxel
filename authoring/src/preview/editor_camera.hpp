#pragma once

#include <voxel/math.hpp>

namespace voxel::authoring {

struct CameraInput {
    Vec2 pointer_delta{};
    float wheel{};
    bool orbit{false};
    bool look{false};
    bool pan{false};
    bool zoom_drag{false};
    bool fly{false};
    Vec3 fly_move{};
    float fly_speed_scale{1.0F};
    float delta_seconds{};
};

class EditorCamera final {
  public:
    void update(const CameraInput& input);
    void frame(const Aabb& bounds);
    void reset();

    [[nodiscard]] Transform transform() const noexcept;
    [[nodiscard]] Vec3 position() const noexcept;
    [[nodiscard]] Vec3 target() const noexcept;
    [[nodiscard]] float distance() const noexcept;
    [[nodiscard]] float fly_speed() const noexcept;
    [[nodiscard]] float fov_degrees() const noexcept;
    void set_fov_degrees(float degrees) noexcept;

  private:
    [[nodiscard]] Vec3 offset_direction() const noexcept;
    void scale_distance(float scale) noexcept;

    Vec3 target_{0.0F, 0.75F, 0.0F};
    float distance_{6.0F};
    float yaw_{radians(35.0F)};
    float pitch_{radians(25.0F)};
    float fov_degrees_{60.0F};
    float fly_speed_{5.0F};
};

} // namespace voxel::authoring
