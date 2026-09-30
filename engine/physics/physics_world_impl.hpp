#pragma once

#include "core/slot_map.hpp"
#include "core/task_pool.hpp"
#include "physics/box_collision.hpp"
#include "physics/broad_phase.hpp"
#include "physics/constraint_graph.hpp"
#include "physics/contact.hpp"
#include "physics/contact_solver.hpp"
#include "physics/ray_cast.hpp"
#include "physics/shape_cast.hpp"

#include <algorithm>
#include <array>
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
    double state_ms{};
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

[[nodiscard]] inline PhysicsContactEvent
make_contact_event(const Contact& contact, bool persisted) noexcept {
    PhysicsContactEvent event{};
    event.phase = !contact.touching ? ContactPhase::Ended
                  : (persisted || contact.was_touching)
                      ? ContactPhase::Persisted
                      : ContactPhase::Began;
    event.rigid_a = contact.shape_a.rigid;
    event.static_a = contact.shape_a.fixed;
    event.rigid_b = contact.shape_b.rigid;
    event.static_b = contact.shape_b.fixed;
    event.normal = contact.manifold.normal;
    if (contact.manifold.point_count > 0) {
        const ManifoldPoint& first = contact.manifold.points[0];
        event.point = first.point;
        event.impulse = first.peak_normal_impulse;
        event.closing_speed = std::max(-first.relative_velocity, 0.0F);
    }
    return event;
}

enum class EdgeSide : std::uint8_t { A = 0, B = 1 };

struct BodyRecord {
    RigidBodyHandle handle{};
    std::uint32_t set{null_link};
    std::uint32_t local{null_link};
    std::uint32_t island{null_link};
    std::uint32_t island_local{null_link};
    std::vector<std::uint32_t> edges;
    bool alive{};
};

struct ContactLink {
    std::uint32_t contact{};
    std::uint32_t body_a{};
    std::uint32_t body_b{};
};

struct Island {
    std::uint32_t set{null_link};
    std::uint32_t local{null_link};
    std::uint32_t remove_count{};
    std::vector<std::uint32_t> bodies;
    std::vector<ContactLink> contacts;
    bool alive{};
};

struct SleepingSet {
    std::vector<std::uint32_t> bodies;
    std::vector<std::uint32_t> contacts;
    std::vector<std::uint32_t> islands;
    std::vector<PhysicsContactEvent> events;
    std::uint32_t touching_points{};
    bool alive{};
};

struct PhysicsWorld::Impl {
    SlotMap<RigidBody, RigidBodyTag> rigid_bodies;
    SlotMap<StaticBody, StaticBodyTag> static_bodies;
    PhysicsSettings settings{};
    PhysicsStats stats{};
    StepTimings timings{};
    PhysicsDebug debug{};
    std::uint64_t step_index{};

    BroadPhase broad_phase;
    std::vector<BodyProxies> rigid_proxies;
    std::vector<BodyProxies> static_proxies;
    std::vector<KinematicMotion> static_motions;

    std::vector<Contact> contacts;
    std::vector<std::uint32_t> free_contacts;
    std::unordered_map<std::uint64_t, std::uint32_t> contact_index;
    std::vector<std::uint32_t> awake_contacts;
    std::vector<std::uint64_t> awake_bits;
    std::vector<std::uint32_t> disabled_contacts;
    ConstraintGraph graph;
    std::vector<std::vector<std::uint32_t>> static_edges;

    std::vector<BodyRecord> bodies;
    std::vector<std::uint32_t> awake_bodies;
    std::vector<Island> islands;
    std::vector<std::uint32_t> free_islands;
    std::vector<std::uint32_t> awake_islands;
    std::vector<SleepingSet> sleeping_sets;
    std::vector<std::uint32_t> free_sets;
    std::uint32_t live_islands{};
    std::uint32_t sleeping_body_count{};
    std::uint32_t sleeping_touching{};
    std::uint32_t sleeping_points{};
    std::uint32_t split_island_id{null_link};
    std::vector<std::uint32_t> change_log;
    std::vector<std::uint32_t> pending_changes;
    std::vector<std::uint8_t> island_awake;

    std::vector<std::uint32_t> collide_ids;
    std::vector<std::vector<std::uint32_t>> changed_blocks;
    std::vector<std::uint32_t> changed_ids;
    std::vector<std::uint32_t> bullet_indices;
    std::vector<float> bullet_hits;
    std::vector<Vec3> travel_snapshot;
    std::vector<PhysicsContactEvent> ended_events;
    std::vector<std::vector<ProxyMove>> proxy_moves;
    std::vector<std::vector<ProxyPair>> pair_candidates;
    std::vector<EventBlock> event_blocks;
    std::vector<std::uint32_t> touching_ids;
    std::vector<ImpactSample> impacts;
    std::vector<PhysicsContactEvent> contact_events;
    std::vector<BodyDelta> deltas;
    std::vector<ActiveBody> active_bodies;
    std::vector<std::uint32_t> body_local;
    std::array<std::span<const std::uint32_t>, graph_color_count> color_lists;
    ContactSolver contact_solver;
    std::unique_ptr<TaskPool> task_pool;
    std::uint32_t task_pool_threads{};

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

    RigidBodyHandle create_body();
    void destroy_body(RigidBodyHandle handle);
    void activate_body(std::uint32_t slot);
    void deactivate_body(std::uint32_t slot);
    void process_body_changes();
    void prepare_queries();
#ifndef NDEBUG
    void validate() const;
#endif

    void sync_rigid_proxies(RigidBodyHandle handle, RigidBody& body);
    void sync_static_proxies(StaticBodyHandle handle, StaticBody& body);
    void move_static_proxies(StaticBodyHandle handle, const StaticBody& body);
    void sync_static_bodies(StepTime time);
    void advance_kinematic_bodies(StepTime time);
    void destroy_proxies(BodyProxies& entry);
    void refresh_proxy_bounds();

    [[nodiscard]] std::vector<std::uint32_t>& edges_of(ShapeRef ref);
    void add_edge(std::uint32_t id, EdgeSide side);
    void remove_edge(std::uint32_t id, EdgeSide side);
    [[nodiscard]] std::uint32_t create_contact(const ProxyPair& pair);
    void destroy_contact(std::uint32_t id, bool wake);
    void remove_contacts_of(RigidBodyHandle handle);
    void remove_contacts_of(StaticBodyHandle handle);
    void list_remove(std::vector<std::uint32_t>& list, std::uint32_t id);
    void awake_add(std::uint32_t id);
    void mark_awake(std::uint32_t id, bool awake);
    void disabled_add(std::uint32_t id);
    void graph_add(std::uint32_t id);
    void graph_remove(std::uint32_t id);
    [[nodiscard]] std::uint32_t body_slot(ShapeRef ref) const noexcept {
        return ref.rigid.index;
    }
    void link_contact(std::uint32_t id);
    void unlink_contact(std::uint32_t id);

    [[nodiscard]] std::uint32_t create_island(std::uint32_t set);
    void destroy_island(std::uint32_t id);
    [[nodiscard]] std::uint32_t merge_islands(std::uint32_t a, std::uint32_t b);
    void split_island(std::uint32_t id);
    void split_pending_island();
    void try_sleep_island(std::uint32_t id);
    void wake_set(std::uint32_t set);
    void force_sleep(std::uint32_t slot);
    void finalize_sleep(StepTime time, PhysicsStats& stats);

    void update_pairs();
    void collide(PhysicsStats& stats);
    void process_contact_changes();
    void collect_contact_events();
    void apply_continuous();
    void wake_kinematic_contacts();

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
