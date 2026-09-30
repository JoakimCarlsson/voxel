#pragma once

#include <cstdint>
#include <vector>
#include <voxel/math.hpp>
#include <voxel/rigid_body.hpp>
#include <voxel/static_body.hpp>

namespace voxel {

struct PhysicsWorldAccess {
    static void refresh_mass_properties(RigidBody& body);
    static void refresh_world_inertia(RigidBody& body) noexcept;
    static void set_pose(RigidBody& body, Vec3 center_of_mass_world,
                         Quat rotation) noexcept;
    static void clear_applied_forces(RigidBody& body) noexcept;
    static void attach_change_log(RigidBody& body,
                                  std::vector<std::uint32_t>* log,
                                  std::uint32_t slot) noexcept {
        body.change_log_ = log;
        body.slot_ = slot;
        body.logged_ = false;
    }
    static void detach_change_log(RigidBody& body) noexcept {
        body.change_log_ = nullptr;
    }
    [[nodiscard]] static bool& logged(RigidBody& body) noexcept {
        return body.logged_;
    }

    [[nodiscard]] static Vec3 applied_force(const RigidBody& body) noexcept {
        return body.applied_force_;
    }
    [[nodiscard]] static Vec3 applied_torque(const RigidBody& body) noexcept {
        return body.applied_torque_;
    }
    [[nodiscard]] static Vec3& linear_velocity(RigidBody& body) noexcept {
        return body.linear_velocity_;
    }
    [[nodiscard]] static Vec3& angular_velocity(RigidBody& body) noexcept {
        return body.angular_velocity_;
    }
    [[nodiscard]] static const Basis&
    inverse_inertia_local(const RigidBody& body) noexcept {
        return body.inverse_inertia_local_;
    }
    [[nodiscard]] static float min_extent(const RigidBody& body) noexcept {
        return body.min_extent_;
    }
    [[nodiscard]] static Vec3 max_extent(const RigidBody& body) noexcept {
        return body.max_extent_;
    }
    [[nodiscard]] static float& sleep_time(RigidBody& body) noexcept {
        return body.sleep_time_;
    }
    [[nodiscard]] static float& sleep_velocity(RigidBody& body) noexcept {
        return body.sleep_velocity_;
    }
    [[nodiscard]] static std::uint32_t& island(RigidBody& body) noexcept {
        return body.island_;
    }
    [[nodiscard]] static bool& sleeping(RigidBody& body) noexcept {
        return body.sleeping_;
    }
    [[nodiscard]] static std::uint32_t
    shape_generation(const RigidBody& body) noexcept {
        return body.shape_generation_;
    }
    [[nodiscard]] static std::uint32_t
    shape_generation(const StaticBody& body) noexcept {
        return body.shape_generation_;
    }
    [[nodiscard]] static bool has_collision(const RigidBody& body) noexcept {
        return body.collidable_;
    }
    static void advance_kinematic(StaticBody& body,
                                  float inverse_step_seconds) noexcept {
        body.advance_kinematic(inverse_step_seconds);
    }
};

} // namespace voxel
