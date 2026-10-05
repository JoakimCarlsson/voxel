#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/box_shape.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

/**
 * @brief A body of box shapes that never responds to forces, optionally driven
 * kinematically.
 *
 * The state lives in the Rust physics world; a body is the C++ mirror of it.
 * Every setter writes through to the world and refreshes the mirror, and a step
 * refreshes the derived velocities of kinematic bodies. A reference to a body
 * stays valid until the body is destroyed.
 */
class StaticBody final {
  public:
    StaticBody(const StaticBody&) = delete;
    StaticBody& operator=(const StaticBody&) = delete;
    StaticBody(StaticBody&&) = delete;
    StaticBody& operator=(StaticBody&&) = delete;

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
    friend struct PhysicsBodyAccess;

    /**
     * @brief Creates the mirror of a body that lives in a physics world.
     * @param world Token of the world that owns the body.
     * @param handle Handle of the body in that world.
     */
    StaticBody(std::uint64_t world, StaticBodyHandle handle) noexcept
        : world_{world}, handle_{handle} {}

    std::uint64_t world_{};
    StaticBodyHandle handle_{};
    std::vector<BoxShape> shapes_;
    Transform transform_{};
    Quat rotation_{};
    Vec3 linear_velocity_{};
    Vec3 angular_velocity_{};
    bool simulated_{true};
    bool kinematic_{};
};

} // namespace voxel
