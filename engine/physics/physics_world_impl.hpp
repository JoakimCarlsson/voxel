#pragma once

#include "core/slot_map.hpp"
#include "core/task_pool.hpp"
#include "physics/box_collision.hpp"
#include "physics/broad_phase.hpp"
#include "physics/contact.hpp"
#include "physics/contact_solver.hpp"
#include "physics/island.hpp"
#include "physics/ray_cast.hpp"
#include "physics/shape_cast.hpp"

#include <cstdint>
#include <memory>
#include <span>
#include <unordered_map>
#include <vector>
#include <voxel/physics_world.hpp>

namespace voxel {

struct StepTimings {
    double step_ms{};
    double broad_phase_ms{};
    double pairs_ms{};
    double prune_ms{};
    double collide_ms{};
    double prepare_ms{};
    double solve_ms{};
    double store_ms{};
    double continuous_ms{};
    double finish_ms{};
    double sleep_ms{};
};

struct StepTime {
    float dt{};
    float inv_dt{};
    float h{};
};

struct ProxyMove {
    BroadPhase::ProxyId proxy{};
    Aabb fat{};
};

struct ProxyPair {
    BroadPhase::ProxyId a{};
    BroadPhase::ProxyId b{};
    std::uint64_t key{};
};

struct BodyProxies {
    std::vector<BroadPhase::ProxyId> proxies;
    std::uint32_t shape_generation{};
};

struct ImpactSample {
    ShapeRef shape_a{};
    ShapeRef shape_b{};
    Vec3 point{};
    Vec3 normal{};
    float closing_speed{};
    float impulse{};
};

struct EventBlock {
    std::vector<PhysicsContactEvent> events;
    std::vector<ImpactSample> impacts;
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
    StepTimings timings{};
    PhysicsDebug debug{};
    std::uint64_t step_index{};
    bool contacts_dirty{true};
    bool partition_dirty{true};
    std::uint32_t awake_count{};
    std::size_t awake_hint{};
    std::uint32_t slot_total{};
    std::uint32_t tail_touching{};
    std::uint32_t tail_points{};
    std::vector<std::uint8_t> sleep_snapshot;
    std::vector<PhysicsContactEvent> tail_events;
    IslandBuilder tail_islands;

    BroadPhase broad_phase;
    std::vector<BodyProxies> rigid_proxies;
    std::vector<BodyProxies> static_proxies;
    std::vector<KinematicMotion> static_motions;
    std::vector<Contact> contacts;
    std::vector<std::uint8_t> contact_flags;
    std::vector<std::vector<ProxyMove>> proxy_moves;
    std::vector<std::vector<ProxyPair>> pair_candidates;
    std::vector<EventBlock> event_blocks;
    std::vector<ImpactSample> impacts;
    std::vector<PhysicsContactEvent> contact_events;
    std::unordered_map<std::uint64_t, std::uint32_t> contact_index;
    std::vector<BodyDelta> deltas;
    std::vector<ActiveBody> active_bodies;
    ContactSolver contact_solver;
    std::unique_ptr<TaskPool> task_pool;
    std::uint32_t task_pool_threads{};
    IslandBuilder islands;
    std::vector<float> island_sleep_time;
    std::vector<bool> island_can_sleep;
    std::vector<std::uint8_t> island_counted;

    [[nodiscard]] TaskPool* pool();
    [[nodiscard]] bool worth_splitting(std::size_t count, std::size_t grain) {
        return count >= 2 * grain && pool() != nullptr;
    }
    template <class Fn>
    void parallel_for(std::size_t count, std::size_t grain, Fn&& fn) {
        TaskPool* workers = pool();
        if (workers != nullptr && count >= 2 * grain) {
            workers->parallel_for(count, grain, fn);
        } else if (count != 0) {
            fn(std::size_t{0}, count);
        }
    }
    void sync_rigid_proxies(RigidBodyHandle handle, RigidBody& body);
    void sync_static_proxies(StaticBodyHandle handle, StaticBody& body);
    void move_static_proxies(StaticBodyHandle handle, const StaticBody& body);
    void advance_kinematic_bodies(StepTime time);
    void wake_kinematic_contacts() noexcept;
    void destroy_proxies(BodyProxies& entry);
    void remove_contacts_of(RigidBodyHandle handle);
    void remove_contacts_of(StaticBodyHandle handle);
    void remove_contact(std::uint32_t index);
    void add_contact(const Contact& contact);
    void place_contact(std::uint32_t index);
    [[nodiscard]] bool contact_asleep(const Contact& contact) const;
    void rebuild_sleep_partition(std::uint32_t slot_count);
    void update_broad_phase(PhysicsStats& stats);
    void update_broad_phase() {
        PhysicsStats scratch{};
        update_broad_phase(scratch);
    }
    void update_pairs();
    void prune_contacts();
    void refresh_proxy_bounds();
    [[nodiscard]] bool kinematic_moving() const;
    void collect_contact_events();
    void apply_continuous();
    void collide(PhysicsStats& stats);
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
