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
 * A dynamic body made of box shapes with mass, velocity and sleep state.
 *
 * The simulation state lives in the Rust physics world; a body is the C++
 * mirror of it. Every setter writes through to the world and refreshes the
 * mirror, and the world refreshes the mirror of every body a step, a query or
 * a destruction changed. A reference to a body stays valid until the body is
 * destroyed, whatever else is created or destroyed meanwhile.
 */
class RigidBody final {
  public:
    RigidBody(const RigidBody&) = delete;
    RigidBody& operator=(const RigidBody&) = delete;
    RigidBody(RigidBody&&) = delete;
    RigidBody& operator=(RigidBody&&) = delete;

    /**
     * @brief Adds a box shape, clamping its half extents to a minimum, and
     * wakes the body.
     * @return The index of the new shape.
     */
    ShapeIndex add_box(const BoxShape& shape);
    /**
     * @brief Removes a shape and wakes the body.
     * @throws std::out_of_range When the index is outside the body.
     */
    void remove_shape(ShapeIndex index);
    /** @brief Removes every shape and wakes the body. */
    void clear_shapes() noexcept;
    /** @return The number of shapes. */
    [[nodiscard]] std::size_t shape_count() const noexcept {
        return shapes_.size();
    }
    /**
     * @return The shape at the index.
     * @throws std::out_of_range When the index is outside the body.
     */
    [[nodiscard]] const BoxShape& box(ShapeIndex index) const;
    /** @return All shapes in index order. */
    [[nodiscard]] std::span<const BoxShape> boxes() const noexcept {
        return shapes_;
    }

    /** @brief Sets position and orientation, orthonormalising the basis, and
     * wakes the body. */
    void set_transform(const Transform& transform) noexcept;
    /** @return The body transform. */
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    /** @brief Sets the position and wakes the body. */
    void set_position(Vec3 position) noexcept;
    /** @return The position. */
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }
    /** @brief Sets the normalised orientation and wakes the body. */
    void set_rotation(Quat rotation) noexcept;
    /** @return The orientation. */
    [[nodiscard]] Quat rotation() const noexcept {
        return rotation_;
    }

    /** @brief Sets the linear velocity and wakes the body. */
    void set_linear_velocity(Vec3 velocity) noexcept;
    /** @return The linear velocity. */
    [[nodiscard]] Vec3 linear_velocity() const noexcept {
        return linear_velocity_;
    }
    /** @brief Sets the angular velocity and wakes the body. */
    void set_angular_velocity(Vec3 velocity) noexcept;
    /** @return The angular velocity. */
    [[nodiscard]] Vec3 angular_velocity() const noexcept {
        return angular_velocity_;
    }
    /** @return The velocity of the body's material at a world position. */
    [[nodiscard]] Vec3 velocity_at_position(Vec3 world_position) const noexcept;

    /**
     * @brief Overrides the mass computed from the shapes and wakes the body.
     * @throws std::invalid_argument When the mass is not positive.
     */
    void set_mass(float kilograms);
    /** @brief Discards the mass override so mass is computed from the shapes
     * again. */
    void reset_mass_properties() noexcept;
    /** @return The mass in kilograms. */
    [[nodiscard]] float mass() const noexcept {
        return mass_;
    }
    /** @return The inverse mass. */
    [[nodiscard]] float inverse_mass() const noexcept {
        return inverse_mass_;
    }
    /** @return The center of mass in body space. */
    [[nodiscard]] Vec3 center_of_mass() const noexcept {
        return center_of_mass_;
    }
    /** @return The center of mass in world space. */
    [[nodiscard]] Vec3 world_center_of_mass() const noexcept {
        return transform_point(transform_, center_of_mass_);
    }
    /** @return The inertia tensor in body space. */
    [[nodiscard]] const Basis& inertia() const noexcept {
        return inertia_;
    }
    /** @return The inverse inertia tensor in world space. */
    [[nodiscard]] const Basis& inverse_inertia_world() const noexcept {
        return inverse_inertia_world_;
    }

    /** @brief Sets the multiplier applied to gravity. */
    void set_gravity_scale(float scale) noexcept;
    /** @return The gravity multiplier. */
    [[nodiscard]] float gravity_scale() const noexcept {
        return gravity_scale_;
    }
    /** @brief Sets the linear damping, clamped to zero or more. */
    void set_linear_damp(float damp) noexcept;
    /** @return The linear damping. */
    [[nodiscard]] float linear_damp() const noexcept {
        return linear_damp_;
    }
    /** @brief Sets the angular damping, clamped to zero or more. */
    void set_angular_damp(float damp) noexcept;
    /** @return The angular damping. */
    [[nodiscard]] float angular_damp() const noexcept {
        return angular_damp_;
    }

    /** @brief Changes linear velocity by an impulse through the center of mass
     * and wakes the body. */
    void apply_central_impulse(Vec3 impulse) noexcept;
    /** @brief Applies an impulse at a world position, changing linear and
     * angular velocity, and wakes the body. */
    void apply_impulse(Vec3 impulse, Vec3 world_position) noexcept;
    /** @brief Changes angular velocity by a torque impulse and wakes the body.
     */
    void apply_torque_impulse(Vec3 impulse) noexcept;
    /** @brief Accumulates a force through the center of mass for the next step
     * and wakes the body. */
    void apply_central_force(Vec3 force) noexcept;
    /** @brief Accumulates a force at a world position, adding its torque, for
     * the next step and wakes the body. */
    void apply_force(Vec3 force, Vec3 world_position) noexcept;
    /** @brief Accumulates a torque for the next step and wakes the body. */
    void apply_torque(Vec3 torque) noexcept;
    /** @brief Sets a force applied every step and wakes the body. */
    void set_constant_force(Vec3 force) noexcept;
    /** @return The force applied every step. */
    [[nodiscard]] Vec3 constant_force() const noexcept {
        return constant_force_;
    }
    /** @brief Sets a torque applied every step and wakes the body. */
    void set_constant_torque(Vec3 torque) noexcept;
    /** @return The torque applied every step. */
    [[nodiscard]] Vec3 constant_torque() const noexcept {
        return constant_torque_;
    }

    /** @return The index of the island the body belongs to. */
    [[nodiscard]] std::uint32_t island() const noexcept {
        return island_;
    }
    /** @return The velocity measure used to decide when the body may sleep. */
    [[nodiscard]] float sleep_velocity() const noexcept {
        return sleep_velocity_;
    }

    /** @brief Includes or excludes the body from simulation. */
    void set_simulated(bool simulated) noexcept;
    /** @return True when the body takes part in simulation. */
    [[nodiscard]] bool simulated() const noexcept {
        return simulated_;
    }

    /** @brief Enables or disables continuous collision detection for the body.
     */
    void set_bullet(bool bullet) noexcept;
    /** @return True when continuous collision detection is enabled. */
    [[nodiscard]] bool bullet() const noexcept {
        return bullet_;
    }

    /** @brief Allows or forbids sleeping; forbidding wakes the body. */
    void set_can_sleep(bool can_sleep) noexcept;
    /** @return True when the body may fall asleep. */
    [[nodiscard]] bool can_sleep() const noexcept {
        return can_sleep_;
    }
    /** @brief Puts the body to sleep, zeroing its velocities, or wakes it. */
    void set_sleeping(bool sleeping) noexcept;
    /** @return True while the body is asleep. */
    [[nodiscard]] bool sleeping() const noexcept {
        return sleeping_;
    }

    /** @brief Associates the body with a voxel grid. */
    void set_voxel_grid(VoxelGridHandle grid) noexcept {
        voxel_grid_ = grid;
    }
    /** @return The associated voxel grid. */
    [[nodiscard]] VoxelGridHandle voxel_grid() const noexcept {
        return voxel_grid_;
    }

  private:
    friend struct PhysicsBodyAccess;

    /**
     * @brief Creates the mirror of a body that lives in a physics world.
     * @param world Token of the world that owns the body.
     * @param handle Handle of the body in that world.
     */
    RigidBody(std::uint64_t world, RigidBodyHandle handle) noexcept
        : world_{world}, handle_{handle} {}

    std::uint64_t world_{};
    RigidBodyHandle handle_{};
    std::vector<BoxShape> shapes_;
    Transform transform_{};
    Quat rotation_{};
    Vec3 linear_velocity_{};
    Vec3 angular_velocity_{};
    Vec3 constant_force_{};
    Vec3 constant_torque_{};
    float mass_{1.0F};
    float inverse_mass_{1.0F};
    Vec3 center_of_mass_{};
    Basis inertia_{};
    Basis inverse_inertia_world_{};
    float gravity_scale_{1.0F};
    float linear_damp_{};
    float angular_damp_{};
    bool simulated_{true};
    bool can_sleep_{true};
    bool bullet_{};
    bool sleeping_{};
    float sleep_velocity_{};
    std::uint32_t island_{};
    VoxelGridHandle voxel_grid_{};
};

} // namespace voxel
