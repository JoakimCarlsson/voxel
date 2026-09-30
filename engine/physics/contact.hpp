#pragma once

#include "physics/broad_phase.hpp"

#include <array>
#include <cstdint>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr std::uint32_t max_manifold_points = 4;
inline constexpr float min_friction_weight = 1e-10F;

struct ManifoldPoint {
    Vec3 point{};
    float separation{};
    float normal_impulse{};
    float total_normal_impulse{};
    float peak_normal_impulse{};
    float relative_velocity{};
    Vec3 local_a{};
    Vec3 local_b{};
    float cached_separation{};
    std::uint32_t feature_id{};
    bool persisted{};
};

struct Manifold {
    Vec3 normal{};
    Vec3 separating_axis{};
    Vec3 local_normal{};
    std::array<ManifoldPoint, max_manifold_points> points{};
    std::uint32_t point_count{};
};

struct FrictionImpulses {
    Vec2 tangent{};
    float twist{};
    Vec3 rolling{};
};

struct Softness {
    float bias_rate{};
    float mass_scale{1.0F};
    float impulse_scale{};
};

struct SoftnessParams {
    float hertz{};
    float damping_ratio{};
    float h{};
};

[[nodiscard]] Softness make_softness(const SoftnessParams& params) noexcept;

struct ContactCache {
    Quat rotation_a{};
    Quat rotation_b{};
    Transform relative_pose{};
    bool valid{};
};

inline constexpr std::uint32_t max_recycled_steps = 32;

struct Contact {
    ShapeRef shape_a{};
    ShapeRef shape_b{};
    BroadPhase::ProxyId proxy_a{BroadPhase::null_proxy};
    BroadPhase::ProxyId proxy_b{BroadPhase::null_proxy};
    Manifold manifold{};
    FrictionImpulses friction_impulses{};
    ContactCache cache{};
    float friction{};
    float restitution{};
    float rolling_resistance{};
    bool touching{};
    bool was_touching{};
    bool solve{};
};

} // namespace voxel
