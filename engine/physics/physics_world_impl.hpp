#pragma once

#include "core/slot_map.hpp"
#include "physics/box_collision.hpp"
#include "physics/broad_phase.hpp"
#include "physics/contact.hpp"
#include "physics/contact_solver.hpp"
#include "physics/island.hpp"
#include "physics/ray_cast.hpp"
#include "physics/shape_cast.hpp"

#include <cstdint>
#include <span>
#include <unordered_map>
#include <vector>
#include <voxel/physics_world.hpp>

namespace voxel {

struct StepTime {
    float dt{};
    float inv_dt{};
    float h{};
};

struct BodyProxies {
    std::vector<BroadPhase::ProxyId> proxies;
    std::uint32_t shape_generation{};
};

struct ActiveContact {
    Contact* contact{};
    ContactBodies bodies{};
};

struct ActiveBody {
    RigidBody* body{};
    BodyDelta* delta{};
};

struct ImpactSample {
    ShapeRef shape_a{};
    ShapeRef shape_b{};
    Vec3 point{};
    Vec3 normal{};
    float closing_speed{};
    float impulse{};
};

[[nodiscard]] inline BoxPose world_pose(const Transform& body,
                                        const BoxShape& shape) noexcept {
    BoxPose pose{};
    pose.half_extents = shape.half_extents;
    pose.center = transform_point(body, shape.transform.origin);
    pose.basis = body.basis * shape.transform.basis;
    return pose;
}

struct PhysicsWorld::Impl {
    SlotMap<RigidBody, RigidBodyTag> rigid_bodies;
    SlotMap<StaticBody, StaticBodyTag> static_bodies;
    PhysicsSettings settings{};
    PhysicsStats stats{};
    PhysicsDebug debug{};
    std::uint64_t step_index{};

    BroadPhase broad_phase;
    std::vector<BodyProxies> rigid_proxies;
    std::vector<BodyProxies> static_proxies;
    std::vector<KinematicMotion> static_motions;
    std::vector<Contact> contacts;
    std::vector<ImpactSample> impacts;
    std::vector<PhysicsContactEvent> contact_events;
    std::unordered_map<std::uint64_t, std::uint32_t> contact_index;
    std::vector<BodyDelta> deltas;
    std::vector<ActiveBody> active_bodies;
    std::vector<ActiveContact> active_contacts;
    std::vector<std::size_t> dynamic_contacts;
    std::vector<std::size_t> static_contacts;
    IslandBuilder islands;
    std::vector<float> island_sleep_time;
    std::vector<bool> island_can_sleep;

    void integrate_velocities(RigidBody& body, float h) const noexcept;
    void integrate_positions(RigidBody& body, StepTime time) const noexcept;

    void sync_rigid_proxies(RigidBodyHandle handle, RigidBody& body);
    void sync_static_proxies(StaticBodyHandle handle, StaticBody& body);
    void move_static_proxies(StaticBodyHandle handle, const StaticBody& body);
    void advance_kinematic_bodies(StepTime time);
    void wake_kinematic_contacts() noexcept;
    void destroy_proxies(BodyProxies& entry);
    void remove_contacts_of(RigidBodyHandle handle);
    void remove_contacts_of(StaticBodyHandle handle);
    void remove_contact(std::uint32_t index);
    void update_broad_phase();
    void update_pairs();
    void prune_contacts();
    void collide(PhysicsStats& stats);
    [[nodiscard]] ContactBodies bodies_of(Contact& contact) noexcept;
    void prepare_contacts(const SolverContext& context);
    void warm_start(std::uint32_t substep) noexcept;
    void solve_contacts(const SolverContext& context, bool use_bias) noexcept;
    void apply_restitution(const SolverContext& context) noexcept;
    void wake_neighbours(std::uint32_t index) noexcept;
    void update_sleep(StepTime time, PhysicsStats& stats);

    [[nodiscard]] BoxPose pose_of(ShapeRef ref) const;
    [[nodiscard]] const BoxShape& shape_of(ShapeRef ref) const;
    [[nodiscard]] std::optional<RayCastHit>
    ray_cast(const RayCastQuery& query) const;
    [[nodiscard]] std::optional<ShapeCastHit>
    shape_cast(const ShapeCastQuery& query) const;
    [[nodiscard]] std::size_t
    shape_overlap(const ShapeOverlapQuery& query,
                  std::span<ShapeOverlapContact> out) const;
    [[nodiscard]] bool excluded(ShapeRef ref, RigidBodyHandle rigid,
                                StaticBodyHandle fixed) const noexcept {
        return (rigid.valid() && ref.rigid == rigid) ||
               (fixed.valid() && ref.fixed == fixed);
    }
    [[nodiscard]] float speculative_distance() const noexcept {
        return 4.0F * settings.linear_slop;
    }
};

struct PhysicsWorldInternal {
    [[nodiscard]] static PhysicsWorld::Impl& of(PhysicsWorld& world) noexcept {
        return *world.impl_;
    }
    [[nodiscard]] static const PhysicsWorld::Impl&
    of(const PhysicsWorld& world) noexcept {
        return *world.impl_;
    }
};

} // namespace voxel
