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

/** Wall-clock milliseconds spent in each phase of the last step. */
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

/** Step duration, its reciprocal and the solver substep length. */
struct StepTime {
    float dt{};
    float inv_dt{};
    float h{};
};

/** A pending broad-phase proxy move to a new fat box. */
struct ProxyMove {
    BroadPhase::ProxyId proxy{};
    Aabb fat{};
};

/** A candidate proxy pair with its packed shape pair key. */
struct ProxyPair {
    BroadPhase::ProxyId a{};
    BroadPhase::ProxyId b{};
    std::uint64_t key{};
};

/** Broad-phase proxies of one body and the shape generation they were built
 * for. */
struct BodyProxies {
    std::vector<BroadPhase::ProxyId> proxies;
    std::uint32_t shape_generation{};
};

/** Impact data for one touching manifold point, gathered for impact reporting.
 */
struct ImpactSample {
    ShapeRef shape_a{};
    ShapeRef shape_b{};
    Vec3 point{};
    Vec3 normal{};
    float closing_speed{};
    float impulse{};
};

/** Per-block output of contact event collection. */
struct EventBlock {
    std::vector<PhysicsContactEvent> events;
    std::vector<ImpactSample> impacts;
};

/**
 * @brief Computes the world pose of a body-local box shape.
 * @param body World transform of the owning body.
 * @param shape Box shape in body space.
 * @return Box pose with world centre and orientation.
 */
[[nodiscard]] inline BoxPose world_pose(const Transform& body,
                                        const BoxShape& shape) noexcept {
    BoxPose pose{};
    pose.half_extents = shape.half_extents;
    pose.center = transform_point(body, shape.transform.origin);
    pose.basis = body.basis * shape.transform.basis;
    return pose;
}

/**
 * @brief Builds the public event describing a contact.
 * @param contact Contact to describe.
 * @param persisted Forces the Persisted phase for touching contacts.
 * @return Event with phase, shapes and first-point data; Ended when not
 * touching.
 */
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

/** Which shape of a contact an edge entry refers to. */
enum class EdgeSide : std::uint8_t { A = 0, B = 1 };

/** Per-slot bookkeeping linking a rigid body to its set, island and contact
 * edges. */
struct BodyRecord {
    RigidBodyHandle handle{};
    std::uint32_t set{null_link};
    std::uint32_t local{null_link};
    std::uint32_t island{null_link};
    std::uint32_t island_local{null_link};
    std::vector<std::uint32_t> edges;
    bool alive{};
};

/** A touching contact recorded in an island with the slots of its two bodies.
 */
struct ContactLink {
    std::uint32_t contact{};
    std::uint32_t body_a{};
    std::uint32_t body_b{};
};

/** A group of awake or sleeping bodies connected by touching contacts. */
struct Island {
    std::uint32_t set{null_link};
    std::uint32_t local{null_link};
    std::uint32_t remove_count{};
    std::vector<std::uint32_t> bodies;
    std::vector<ContactLink> contacts;
    bool alive{};
};

/** Bodies, contacts and islands that fell asleep together. */
struct SleepingSet {
    std::vector<std::uint32_t> bodies;
    std::vector<std::uint32_t> contacts;
    std::vector<std::uint32_t> islands;
    std::vector<PhysicsContactEvent> events;
    std::uint32_t touching_points{};
    bool alive{};
};

/** Private state and operations of PhysicsWorld. */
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

    /**
     * @brief Returns the worker pool sized from the settings, creating or
     * resizing it on demand.
     * @return The pool, or null when one thread is configured.
     */
    [[nodiscard]] TaskPool* pool();
    /**
     * @brief Tells whether a range is large enough to run on the pool.
     * @param count Number of items.
     * @param grain Minimum items per task.
     * @return True when at least two grains exist and a pool is available.
     */
    [[nodiscard]] bool worth_splitting(std::size_t count, std::size_t grain) {
        return count >= 2 * grain && pool() != nullptr;
    }
    /**
     * @brief Runs a range function over [0, count), in parallel when
     * worthwhile.
     * @param count Number of items.
     * @param grain Minimum items per task.
     * @param fn Callable taking a begin and end index.
     */
    template <class Fn>
    void parallel_for(std::size_t count, std::size_t grain, Fn&& fn) {
        TaskPool* workers = pool();
        if (workers != nullptr && count >= 2 * grain) {
            workers->parallel_for(count, grain, fn);
        } else if (count != 0) {
            fn(std::size_t{0}, count);
        }
    }

    /**
     * @brief Creates a rigid body and registers it with the world.
     * @return Handle of the new body.
     */
    RigidBodyHandle create_body();
    /**
     * @brief Removes a rigid body together with its proxies and contacts.
     * @param handle Body to destroy.
     */
    void destroy_body(RigidBodyHandle handle);
    /**
     * @brief Adds a body to the awake set in a fresh island.
     * @param slot Body slot.
     */
    void activate_body(std::uint32_t slot);
    /**
     * @brief Removes a body from simulation, waking its set and dropping its
     * contacts.
     * @param slot Body slot.
     */
    void deactivate_body(std::uint32_t slot);
    /** @brief Applies logged body changes in slot order: mass refresh,
     * activation, wake or sleep, and proxy sync. */
    void process_body_changes();
    /** @brief Brings bodies, static proxies and proxy bounds up to date so
     * spatial queries are valid. */
    void prepare_queries();
#ifndef NDEBUG
    /** @brief Aborts with a message when the set, island, contact and graph
     * bookkeeping is inconsistent. */
    void validate() const;
#endif

    /**
     * @brief Rebuilds a rigid body proxies when its shapes changed.
     * @param handle Body handle.
     * @param body Body whose shapes are mirrored.
     */
    void sync_rigid_proxies(RigidBodyHandle handle, RigidBody& body);
    /**
     * @brief Rebuilds a static body proxies when its shapes or pose changed.
     * @param handle Body handle.
     * @param body Body whose shapes are mirrored.
     */
    void sync_static_proxies(StaticBodyHandle handle, StaticBody& body);
    /**
     * @brief Moves the proxies of a kinematic body that left their fat boxes.
     * @param handle Body handle.
     * @param body Body providing the current pose.
     */
    void move_static_proxies(StaticBodyHandle handle, const StaticBody& body);
    /**
     * @brief Advances kinematic bodies, syncs and moves static proxies, and
     * wakes bodies resting on moving ones.
     * @param time Step timing.
     */
    void sync_static_bodies(StepTime time);
    /**
     * @brief Derives velocities of simulated kinematic bodies and records their
     * motion.
     * @param time Step timing.
     */
    void advance_kinematic_bodies(StepTime time);
    /**
     * @brief Destroys all proxies of an entry and resets its generation.
     * @param entry Proxy list to clear.
     */
    void destroy_proxies(BodyProxies& entry);
    /** @brief Enlarges the fat boxes of awake bodies whose tight boxes escaped
     * them. */
    void refresh_proxy_bounds();

    /**
     * @brief Returns the contact edge list of a shape owner.
     * @param ref Shape whose body is looked up.
     * @return Edge list of the static or rigid body.
     */
    [[nodiscard]] std::vector<std::uint32_t>& edges_of(ShapeRef ref);
    /**
     * @brief Appends a contact to the edge list of one of its shapes.
     * @param id Contact id.
     * @param side Which shape of the contact.
     */
    void add_edge(std::uint32_t id, EdgeSide side);
    /**
     * @brief Removes a contact from the edge list of one of its shapes.
     * @param id Contact id.
     * @param side Which shape of the contact.
     */
    void remove_edge(std::uint32_t id, EdgeSide side);
    /**
     * @brief Creates a contact for a proxy pair and files it as awake or
     * disabled.
     * @param pair Candidate pair.
     * @return Id of the new contact.
     */
    [[nodiscard]] std::uint32_t create_contact(const ProxyPair& pair);
    /**
     * @brief Destroys a contact and releases it from every list it belongs to.
     * @param id Contact id.
     * @param wake Wakes sleeping bodies that were resting through the contact.
     */
    void destroy_contact(std::uint32_t id, bool wake);
    /**
     * @brief Destroys every contact of a rigid body, waking its neighbours.
     * @param handle Body handle.
     */
    void remove_contacts_of(RigidBodyHandle handle);
    /**
     * @brief Destroys every contact of a static body, waking its neighbours.
     * @param handle Body handle.
     */
    void remove_contacts_of(StaticBodyHandle handle);
    /**
     * @brief Swap-removes a contact from the list that holds it, fixing the
     * moved entry.
     * @param list List containing the contact.
     * @param id Contact id.
     */
    void list_remove(std::vector<std::uint32_t>& list, std::uint32_t id);
    /**
     * @brief Files a contact in the awake list.
     * @param id Contact id.
     */
    void awake_add(std::uint32_t id);
    /**
     * @brief Sets or clears the contact bit in the awake bitmap.
     * @param id Contact id.
     * @param awake New bit value.
     */
    void mark_awake(std::uint32_t id, bool awake);
    /**
     * @brief Files a contact in the disabled list, used when neither body is
     * awake.
     * @param id Contact id.
     */
    void disabled_add(std::uint32_t id);
    /**
     * @brief Inserts a touching contact into the constraint graph.
     * @param id Contact id.
     */
    void graph_add(std::uint32_t id);
    /**
     * @brief Removes a contact from the constraint graph.
     * @param id Contact id.
     */
    void graph_remove(std::uint32_t id);
    /**
     * @brief Returns the rigid body slot of a shape.
     * @param ref Shape reference.
     * @return Slot index.
     */
    [[nodiscard]] std::uint32_t body_slot(ShapeRef ref) const noexcept {
        return ref.rigid.index;
    }
    /**
     * @brief Joins the islands of a newly touching contact bodies, waking
     * sleeping sets.
     * @param id Contact id.
     */
    void link_contact(std::uint32_t id);
    /**
     * @brief Removes a contact from its island and counts the removal for later
     * splitting.
     * @param id Contact id.
     */
    void unlink_contact(std::uint32_t id);

    /**
     * @brief Creates an empty island in a set.
     * @param set Awake set or sleeping set id.
     * @return Island id.
     */
    [[nodiscard]] std::uint32_t create_island(std::uint32_t set);
    /**
     * @brief Removes an island from its set and recycles its id.
     * @param id Island id.
     */
    void destroy_island(std::uint32_t id);
    /**
     * @brief Merges two islands into the larger one.
     * @param a First island id, or null.
     * @param b Second island id, or null.
     * @return Id of the surviving island, or null when both are null.
     */
    [[nodiscard]] std::uint32_t merge_islands(std::uint32_t a, std::uint32_t b);
    /**
     * @brief Splits an island into its connected components.
     * @param id Island id.
     */
    void split_island(std::uint32_t id);
    /** @brief Splits the island chosen by the last sleep pass if it still has
     * removed contacts. */
    void split_pending_island();
    /**
     * @brief Moves an island into a new sleeping set unless it still needs
     * splitting.
     * @param id Island id.
     */
    void try_sleep_island(std::uint32_t id);
    /**
     * @brief Returns a sleeping set to the awake state.
     * @param set Sleeping set id.
     */
    void wake_set(std::uint32_t set);
    /**
     * @brief Puts the island of a body to sleep immediately, splitting it first
     * if needed.
     * @param slot Body slot.
     */
    void force_sleep(std::uint32_t slot);
    /**
     * @brief Updates sleep timers, picks an island to split and sleeps rested
     * islands.
     * @param time Step timing.
     * @param stats Receives the island count.
     */
    void finalize_sleep(StepTime time, PhysicsStats& stats);

    /** @brief Creates contacts for new broad-phase pairs of moved proxies and
     * clears the move list. */
    void update_pairs();
    /**
     * @brief Runs narrow-phase collision on awake contacts and applies touching
     * changes.
     * @param stats Receives the recycled contact count.
     */
    void collide(PhysicsStats& stats);
    /** @brief Applies touching and ended transitions found by collide in
     * contact id order. */
    void process_contact_changes();
    /** @brief Gathers ended, persisted and sleeping contact events and impact
     * samples for the step. */
    void collect_contact_events();
    /** @brief Retreats fast bodies, and bullets against dynamic bodies, to
     * their earliest time of impact. */
    void apply_continuous();
    /** @brief Wakes sleeping sets touching kinematic bodies that are moving. */
    void wake_kinematic_contacts();

    /**
     * @brief Returns the world pose of a shape.
     * @param ref Shape reference.
     * @return World box pose.
     */
    [[nodiscard]] BoxPose pose_of(ShapeRef ref) const;
    /**
     * @brief Returns the stored box of a shape.
     * @param ref Shape reference.
     * @return Box in body space.
     */
    [[nodiscard]] const BoxShape& shape_of(ShapeRef ref) const;
    /**
     * @brief Finds the nearest shape hit by a ray.
     * @param query Ray origin and translation.
     * @return The hit, or nothing; equal fractions resolve by packed shape
     * order.
     */
    [[nodiscard]] std::optional<RayCastHit>
    ray_cast(const RayCastQuery& query) const;
    /**
     * @brief Sweeps a box and finds the first shape it hits.
     * @param query Box, start pose, translation and exclusions.
     * @return The hit, or nothing; equal fractions resolve by packed shape
     * order.
     */
    [[nodiscard]] std::optional<ShapeCastHit>
    shape_cast(const ShapeCastQuery& query) const;
    /**
     * @brief Collects penetrating contact points between a box and the world.
     * @param query Box pose and exclusions.
     * @param out Storage for contacts.
     * @return Number of contacts written, from the lowest-ordered candidate
     * shapes.
     */
    [[nodiscard]] std::size_t
    shape_overlap(const ShapeOverlapQuery& query,
                  std::span<ShapeOverlapContact> out) const;
    /**
     * @brief Tells whether a shape belongs to an excluded body.
     * @param ref Shape reference.
     * @param rigid Excluded rigid body, possibly invalid.
     * @param fixed Excluded static body, possibly invalid.
     * @return True when the shape owner matches an exclusion.
     */
    [[nodiscard]] bool excluded(ShapeRef ref, RigidBodyHandle rigid,
                                StaticBodyHandle fixed) const noexcept {
        return (rigid.valid() && ref.rigid == rigid) ||
               (fixed.valid() && ref.fixed == fixed);
    }
    /** @brief Returns the distance within which contacts are created before
     * touching. */
    [[nodiscard]] float speculative_distance() const noexcept {
        return 4.0F * settings.linear_slop;
    }
};

/** Gives internal code access to a PhysicsWorld implementation. */
struct PhysicsWorldInternal {
    /**
     * @brief Returns the implementation of a world.
     * @param world World to inspect.
     * @return Mutable implementation.
     */
    [[nodiscard]] static PhysicsWorld::Impl& of(PhysicsWorld& world) noexcept {
        return *world.impl_;
    }
    /**
     * @brief Returns the implementation of a world.
     * @param world World to inspect.
     * @return Read-only implementation.
     */
    [[nodiscard]] static const PhysicsWorld::Impl&
    of(const PhysicsWorld& world) noexcept {
        return *world.impl_;
    }
};

} // namespace voxel
