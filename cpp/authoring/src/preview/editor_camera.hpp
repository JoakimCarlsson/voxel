#pragma once

#include <voxel/math.hpp>

namespace voxel::authoring {

/** @brief One frame of viewport input driving the editor camera: pointer
 * motion, wheel, mode flags and fly movement. */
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

/** @brief Orbit, look, pan, zoom and fly camera that always looks at a target
 * point. */
class EditorCamera final {
  public:
    /**
     * @brief Applies one frame of input: orbit or look rotation, pan, drag
     * zoom, wheel zoom or fly speed, and fly movement.
     * @param input Input for this frame.
     */
    void update(const CameraInput& input);
    /**
     * @brief Centres the camera on bounds and backs off to fit them.
     * @param bounds World-space box to frame.
     */
    void frame(const Aabb& bounds);
    /** @brief Restores the default view and fly speed. */
    void reset();

    /** @brief Returns the camera pose looking from its position at the target.
     */
    [[nodiscard]] Transform transform() const noexcept;
    /** @brief Returns the eye position. */
    [[nodiscard]] Vec3 position() const noexcept;
    /** @brief Returns the point being looked at. */
    [[nodiscard]] Vec3 target() const noexcept;
    /** @brief Returns the distance from eye to target. */
    [[nodiscard]] float distance() const noexcept;
    /** @brief Returns the base fly speed in meters per second. */
    [[nodiscard]] float fly_speed() const noexcept;
    /** @brief Returns the vertical field of view in degrees. */
    [[nodiscard]] float fov_degrees() const noexcept;
    /**
     * @brief Sets the field of view, clamped to 20 through 110 degrees.
     * @param degrees Vertical field of view.
     */
    void set_fov_degrees(float degrees) noexcept;

  private:
    /** @brief Returns the unit vector from the target toward the eye, from yaw
     * and pitch. */
    [[nodiscard]] Vec3 offset_direction() const noexcept;
    /**
     * @brief Multiplies the distance by a factor, clamped to the allowed range.
     * @param scale Factor to apply.
     */
    void scale_distance(float scale) noexcept;

    Vec3 target_{0.0F, 0.75F, 0.0F};
    float distance_{6.0F};
    float yaw_{radians(35.0F)};
    float pitch_{radians(25.0F)};
    float fov_degrees_{60.0F};
    float fly_speed_{5.0F};
};

} // namespace voxel::authoring
