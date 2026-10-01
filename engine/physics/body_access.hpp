#pragma once

#include <cstdint>
#include <vector>
#include <voxel/math.hpp>
#include <voxel/rigid_body.hpp>
#include <voxel/static_body.hpp>

namespace voxel {

/** Friend bridge that gives the physics world access to private body state. */
struct PhysicsWorldAccess {
    /**
     * @brief Recomputes mass, centre of mass, inertia and extents when shapes
     * changed.
     * @param body Body to refresh; skipped when its mass generation is current.
     */
    static void refresh_mass_properties(RigidBody& body);
    /**
     * @brief Rebuilds the world-space inverse inertia from the current
     * rotation.
     * @param body Body to refresh.
     */
    static void refresh_world_inertia(RigidBody& body) noexcept;
    /**
     * @brief Places a body so its centre of mass sits at a world position.
     * @param body Body to move.
     * @param center_of_mass_world Target world position of the centre of mass.
     * @param rotation Target orientation; must be normalised.
     */
    static void set_pose(RigidBody& body, Vec3 center_of_mass_world,
                         Quat rotation) noexcept;
    /**
     * @brief Zeroes the force and torque accumulated for the current step.
     * @param body Body to clear.
     */
    static void clear_applied_forces(RigidBody& body) noexcept;
    /**
     * @brief Connects a body to the world change log and resets its logged
     * flag.
     * @param body Body to attach.
     * @param log Log that receives the slot when the body changes.
     * @param slot Slot index pushed to the log.
     */
    static void attach_change_log(RigidBody& body,
                                  std::vector<std::uint32_t>* log,
                                  std::uint32_t slot) noexcept {
        body.change_log_ = log;
        body.slot_ = slot;
        body.logged_ = false;
    }
    /**
     * @brief Disconnects a body from the world change log.
     * @param body Body to detach.
     */
    static void detach_change_log(RigidBody& body) noexcept {
        body.change_log_ = nullptr;
    }
    /** @brief Returns the flag recording whether the body is already in the
     * change log. */
    [[nodiscard]] static bool& logged(RigidBody& body) noexcept {
        return body.logged_;
    }

    /** @brief Returns the force accumulated for the current step. */
    [[nodiscard]] static Vec3 applied_force(const RigidBody& body) noexcept {
        return body.applied_force_;
    }
    /** @brief Returns the torque accumulated for the current step. */
    [[nodiscard]] static Vec3 applied_torque(const RigidBody& body) noexcept {
        return body.applied_torque_;
    }
    /** @brief Returns the body linear velocity for in-place modification. */
    [[nodiscard]] static Vec3& linear_velocity(RigidBody& body) noexcept {
        return body.linear_velocity_;
    }
    /** @brief Returns the body angular velocity for in-place modification. */
    [[nodiscard]] static Vec3& angular_velocity(RigidBody& body) noexcept {
        return body.angular_velocity_;
    }
    /** @brief Returns the inverse inertia tensor in the body frame. */
    [[nodiscard]] static const Basis&
    inverse_inertia_local(const RigidBody& body) noexcept {
        return body.inverse_inertia_local_;
    }
    /** @brief Returns the smallest box half extent of the body. */
    [[nodiscard]] static float min_extent(const RigidBody& body) noexcept {
        return body.min_extent_;
    }
    /** @brief Returns the per-axis farthest reach of the body from its centre
     * of mass. */
    [[nodiscard]] static Vec3 max_extent(const RigidBody& body) noexcept {
        return body.max_extent_;
    }
    /** @brief Returns the time the body has been below the sleep thresholds. */
    [[nodiscard]] static float& sleep_time(RigidBody& body) noexcept {
        return body.sleep_time_;
    }
    /** @brief Returns the motion measure the sleep test last computed for the
     * body. */
    [[nodiscard]] static float& sleep_velocity(RigidBody& body) noexcept {
        return body.sleep_velocity_;
    }
    /** @brief Returns the representative island body slot stored on the body.
     */
    [[nodiscard]] static std::uint32_t& island(RigidBody& body) noexcept {
        return body.island_;
    }
    /** @brief Returns the body sleeping flag for in-place modification. */
    [[nodiscard]] static bool& sleeping(RigidBody& body) noexcept {
        return body.sleeping_;
    }
    /** @brief Returns the counter that increments whenever the rigid body
     * shapes change. */
    [[nodiscard]] static std::uint32_t
    shape_generation(const RigidBody& body) noexcept {
        return body.shape_generation_;
    }
    /** @brief Returns the counter that increments whenever the static body
     * shapes or pose change. */
    [[nodiscard]] static std::uint32_t
    shape_generation(const StaticBody& body) noexcept {
        return body.shape_generation_;
    }
    /** @brief Returns whether the body has shapes with positive mass and so can
     * collide. */
    [[nodiscard]] static bool has_collision(const RigidBody& body) noexcept {
        return body.collidable_;
    }
    /**
     * @brief Derives kinematic velocities from the pose change since the last
     * step.
     * @param body Kinematic body to advance.
     * @param inverse_step_seconds Reciprocal of the step duration.
     */
    static void advance_kinematic(StaticBody& body,
                                  float inverse_step_seconds) noexcept {
        body.advance_kinematic(inverse_step_seconds);
    }
};

} // namespace voxel
