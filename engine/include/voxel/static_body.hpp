#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/box_shape.hpp>
#include <voxel/math.hpp>

namespace voxel {

/**
 * @brief A body of box shapes that never responds to forces, optionally driven
 * kinematically.
 */
class StaticBody final {
  public:
    /**
     * @brief Appends a box shape, raising its half extents to the minimum.
     * @return The index of the new shape.
     */
    ShapeIndex add_box(const BoxShape& shape);
    /**
     * @brief Removes a shape, shifting later shapes down.
     * @throws std::out_of_range If the index is outside the body.
     */
    void remove_shape(ShapeIndex index);
    /** @brief Removes every shape. */
    void clear_shapes() noexcept;
    /** @brief Returns the number of shapes. */
    [[nodiscard]] std::size_t shape_count() const noexcept {
        return shapes_.size();
    }
    /**
     * @brief Returns a shape by index.
     * @throws std::out_of_range If the index is outside the body.
     */
    [[nodiscard]] const BoxShape& box(ShapeIndex index) const;
    /** @brief Returns all shapes in index order. */
    [[nodiscard]] std::span<const BoxShape> boxes() const noexcept {
        return shapes_;
    }

    /**
     * @brief Sets the pose, normalizing the rotation; a pose change clears
     * velocities unless a simulated kinematic body is being moved.
     */
    void set_transform(const Transform& transform) noexcept;
    /** @brief Returns the current pose. */
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    /** @brief Sets the world position, keeping the rotation. */
    void set_position(Vec3 position) noexcept;
    /** @brief Returns the world position. */
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }
    /** @brief Sets the rotation, normalizing it and keeping the position. */
    void set_rotation(Quat rotation) noexcept;
    /** @brief Returns the rotation. */
    [[nodiscard]] Quat rotation() const noexcept {
        return rotation_;
    }

    /**
     * @brief Enables or disables simulation; a change resets velocities and
     * teleports a kinematic body.
     */
    void set_simulated(bool simulated) noexcept;
    /** @brief Reports whether the body takes part in simulation. */
    [[nodiscard]] bool simulated() const noexcept {
        return simulated_;
    }

    /**
     * @brief Marks the body as kinematic, so pose changes between steps become
     * velocities.
     */
    void set_kinematic(bool kinematic) noexcept;
    /** @brief Reports whether the body is kinematic. */
    [[nodiscard]] bool kinematic() const noexcept {
        return kinematic_;
    }
    /**
     * @brief Returns the linear velocity derived from the last step, in meters
     * per second.
     */
    [[nodiscard]] Vec3 linear_velocity() const noexcept {
        return linear_velocity_;
    }
    /**
     * @brief Returns the angular velocity derived from the last step, in
     * radians per second.
     */
    [[nodiscard]] Vec3 angular_velocity() const noexcept {
        return angular_velocity_;
    }
    /** @brief Reports whether either velocity is nonzero. */
    [[nodiscard]] bool moving() const noexcept {
        return linear_velocity_ != Vec3{} || angular_velocity_ != Vec3{};
    }

  private:
    friend struct PhysicsWorldAccess;

    /**
     * @brief Stores the pose and, unless a simulated kinematic move, resets
     * stepped state and velocities.
     */
    void set_pose(const Transform& transform, Quat rotation) noexcept;
    /**
     * @brief Derives velocities from the pose change since the previous step.
     * @param inverse_step_seconds Reciprocal of the step duration.
     */
    void advance_kinematic(float inverse_step_seconds) noexcept;

    std::vector<BoxShape> shapes_;
    Transform transform_{};
    Quat rotation_{};
    Vec3 stepped_position_{};
    Quat stepped_rotation_{};
    Vec3 linear_velocity_{};
    Vec3 angular_velocity_{};
    std::uint32_t shape_generation_{1};
    bool simulated_{true};
    bool kinematic_{};
    bool teleport_{};
};

} // namespace voxel
