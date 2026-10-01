#include "core/profiling.hpp"
#include "physics/body_access.hpp"
#include "physics/contact_recycle.hpp"
#include "physics/physics_world_impl.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <bit>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <limits>
#include <numbers>
#include <optional>
#include <span>
#include <thread>
#include <vector>
#include <voxel/physics_world.hpp>

namespace voxel {

namespace {

constexpr std::uint32_t max_automatic_threads = 8;
constexpr float fast_travel_fraction = 0.5F;
constexpr float max_aabb_margin = 0.05F;
constexpr float aabb_margin_fraction = 0.125F;

constexpr std::size_t max_overlap_candidates = 64;

/**
 * @brief Tells whether every component of a vector is finite.
 * @param v Vector to test.
 * @return True when no component is NaN or infinite.
 */
[[nodiscard]] bool is_finite(Vec3 v) noexcept {
    return std::isfinite(v.x) && std::isfinite(v.y) && std::isfinite(v.z);
}

/**
 * @brief Tells whether every axis of a basis is finite.
 * @param basis Basis to test.
 * @return True when no component is NaN or infinite.
 */
[[nodiscard]] bool is_finite(const Basis& basis) noexcept {
    return is_finite(basis.x) && is_finite(basis.y) && is_finite(basis.z);
}

/**
 * @brief Tells whether query half extents are finite and at least the minimum
 * box size.
 * @param half_extents Extents to test.
 * @return True when usable for a query.
 */
[[nodiscard]] bool valid_query_extents(Vec3 half_extents) noexcept {
    return is_finite(half_extents) && half_extents.x >= min_box_half_extent &&
           half_extents.y >= min_box_half_extent &&
           half_extents.z >= min_box_half_extent;
}

/**
 * @brief Computes how far a proxy fat box extends beyond its tight box.
 * @param shape Box the proxy represents.
 * @return Margin capped at max_aabb_margin and proportional to the box size.
 */
[[nodiscard]] float shape_margin(const BoxShape& shape) noexcept {
    const float extent = std::max(
        {shape.half_extents.x, shape.half_extents.y, shape.half_extents.z});
    return std::min(max_aabb_margin, aabb_margin_fraction * 2.0F * extent);
}

/** Scope guard that adds its lifetime in milliseconds to a sink. */
class SectionTimer {
  public:
    /**
     * @brief Starts timing.
     * @param sink Accumulator that receives the elapsed milliseconds on
     * destruction.
     */
    explicit SectionTimer(double& sink) noexcept
        : sink_(sink), start_(std::chrono::steady_clock::now()) {}
    /** @brief Adds the elapsed milliseconds to the sink. */
    ~SectionTimer() {
        sink_ += std::chrono::duration<double, std::milli>(
                     std::chrono::steady_clock::now() - start_)
                     .count();
    }
    /** @brief Timers are not copyable. */
    SectionTimer(const SectionTimer&) = delete;
    /** @brief Timers are not copy assignable. */
    SectionTimer& operator=(const SectionTimer&) = delete;

  private:
    double& sink_;
    std::chrono::steady_clock::time_point start_;
};

} // namespace

TaskPool* PhysicsWorld::Impl::pool() {
    std::uint32_t threads = settings.worker_threads;
    if (threads == 0) {
        threads = std::min(std::max(std::thread::hardware_concurrency(), 1U),
                           max_automatic_threads);
    }
    if (threads <= 1) {
        task_pool.reset();
        task_pool_threads = 0;
        return nullptr;
    }
    if (!task_pool || task_pool_threads != threads) {
        task_pool = std::make_unique<TaskPool>(threads);
        task_pool_threads = threads;
    }
    return task_pool.get();
}

const BoxShape& PhysicsWorld::Impl::shape_of(ShapeRef ref) const {
    if (ref.is_static()) {
        return static_bodies.at(ref.fixed).box(ref.shape);
    }
    return rigid_bodies.at(ref.rigid).box(ref.shape);
}

BoxPose PhysicsWorld::Impl::pose_of(ShapeRef ref) const {
    if (ref.is_static()) {
        const StaticBody& body = static_bodies.at(ref.fixed);
        return world_pose(body.transform(), body.box(ref.shape));
    }
    const RigidBody& body = rigid_bodies.at(ref.rigid);
    return world_pose(body.transform(), body.box(ref.shape));
}

void PhysicsWorld::Impl::destroy_proxies(BodyProxies& entry) {
    for (const BroadPhase::ProxyId proxy : entry.proxies) {
        broad_phase.destroy_proxy(proxy);
    }
    entry.proxies.clear();
    entry.shape_generation = 0;
}

void PhysicsWorld::Impl::sync_rigid_proxies(RigidBodyHandle handle,
                                            RigidBody& body) {
    if (rigid_proxies.size() <= handle.index) {
        rigid_proxies.resize(handle.index + 1);
    }
    BodyProxies& entry = rigid_proxies[handle.index];
    const std::uint32_t generation = PhysicsWorldAccess::shape_generation(body);
    const bool collidable = PhysicsWorldAccess::has_collision(body);
    if (entry.shape_generation == generation) {
        return;
    }
    destroy_proxies(entry);
    remove_contacts_of(handle);
    entry.shape_generation = generation;
    if (!collidable || !body.simulated()) {
        return;
    }
    const float speculative = speculative_distance();
    for (ShapeIndex i = 0; i < body.shape_count(); ++i) {
        const BoxShape& shape = body.box(i);
        const Aabb tight =
            grow(box_aabb(world_pose(body.transform(), shape)), speculative);
        const Aabb fat = grow(tight, shape_margin(shape));
        entry.proxies.push_back(
            broad_phase.create_proxy(ShapeRef{handle, {}, i}, fat));
    }
}

void PhysicsWorld::Impl::sync_static_proxies(StaticBodyHandle handle,
                                             StaticBody& body) {
    if (static_proxies.size() <= handle.index) {
        static_proxies.resize(handle.index + 1);
    }
    BodyProxies& entry = static_proxies[handle.index];
    const std::uint32_t generation = PhysicsWorldAccess::shape_generation(body);
    if (entry.shape_generation == generation) {
        return;
    }
    destroy_proxies(entry);
    remove_contacts_of(handle);
    entry.shape_generation = generation;
    if (!body.simulated()) {
        return;
    }
    const float speculative = speculative_distance();
    for (ShapeIndex i = 0; i < body.shape_count(); ++i) {
        const BoxShape& shape = body.box(i);
        const Aabb fat =
            grow(box_aabb(world_pose(body.transform(), shape)), speculative);
        entry.proxies.push_back(broad_phase.create_proxy(
            ShapeRef{{}, handle, i}, fat, body.kinematic()));
    }
}

void PhysicsWorld::Impl::move_static_proxies(StaticBodyHandle handle,
                                             const StaticBody& body) {
    const float speculative = speculative_distance();
    BodyProxies& entry = static_proxies[handle.index];
    for (ShapeIndex i = 0; i < entry.proxies.size(); ++i) {
        const BoxShape& shape = body.box(i);
        const Aabb tight =
            grow(box_aabb(world_pose(body.transform(), shape)), speculative);
        const BroadPhase::ProxyId proxy = entry.proxies[i];
        if (!contains(broad_phase.fat_aabb(proxy), tight)) {
            broad_phase.move_proxy(proxy, grow(tight, shape_margin(shape)));
        }
    }
}

void PhysicsWorld::Impl::advance_kinematic_bodies(StepTime time) {
    static_motions.assign(static_proxies.size(), KinematicMotion{});
    for (const StaticBodyHandle handle : static_bodies.handles()) {
        StaticBody& body = static_bodies.at(handle);
        if (!body.kinematic() || !body.simulated()) {
            continue;
        }
        PhysicsWorldAccess::advance_kinematic(body, time.inv_dt);
        if (static_motions.size() <= handle.index) {
            static_motions.resize(handle.index + 1);
        }
        static_motions[handle.index] =
            KinematicMotion{body.linear_velocity(), body.angular_velocity(),
                            body.transform().origin};
    }
}

void PhysicsWorld::Impl::sync_static_bodies(StepTime time) {
    advance_kinematic_bodies(time);
    for (const StaticBodyHandle handle : static_bodies.handles()) {
        StaticBody& body = static_bodies.at(handle);
        sync_static_proxies(handle, body);
        if (body.kinematic() && body.simulated()) {
            move_static_proxies(handle, body);
        }
    }
    wake_kinematic_contacts();
}

void PhysicsWorld::Impl::wake_kinematic_contacts() {
    for (const StaticBodyHandle handle : static_bodies.handles()) {
        const StaticBody& body = static_bodies.at(handle);
        if (!body.kinematic() || !body.moving() ||
            handle.index >= static_edges.size()) {
            continue;
        }
        for (const std::uint32_t key : static_edges[handle.index]) {
            const std::uint32_t set =
                bodies[contacts[key >> 1U].shape_a.rigid.index].set;
            if (set != awake_set && set != null_link) {
                wake_set(set);
            }
        }
    }
}

void PhysicsWorld::Impl::refresh_proxy_bounds() {
    const float speculative = speculative_distance();
    const std::size_t count = awake_bodies.size();
    if (count == 0) {
        return;
    }
    constexpr std::size_t grain = 256;
    const std::size_t blocks = (count + grain - 1) / grain;
    if (proxy_moves.size() < blocks) {
        proxy_moves.resize(blocks);
    }
    for (std::size_t block = 0; block < blocks; ++block) {
        proxy_moves[block].clear();
    }
    const auto refresh = [&](std::size_t begin, std::size_t end) {
        std::vector<ProxyMove>& moves = proxy_moves[begin / grain];
        for (std::size_t index = begin; index < end; ++index) {
            const std::uint32_t slot = awake_bodies[index];
            if (slot >= rigid_proxies.size()) {
                continue;
            }
            const RigidBody& body = rigid_bodies.at(bodies[slot].handle);
            const BodyProxies& entry = rigid_proxies[slot];
            for (ShapeIndex i = 0; i < entry.proxies.size(); ++i) {
                const BoxShape& shape = body.box(i);
                const Aabb tight = grow(
                    box_aabb(world_pose(body.transform(), shape)), speculative);
                const BroadPhase::ProxyId proxy = entry.proxies[i];
                if (!contains(broad_phase.fat_aabb(proxy), tight)) {
                    moves.push_back({proxy, grow(tight, shape_margin(shape))});
                }
            }
        }
    };
    parallel_for(count, grain, refresh);
    for (std::size_t block = 0; block < blocks; ++block) {
        for (const ProxyMove& move : proxy_moves[block]) {
            broad_phase.move_proxy(move.proxy, move.fat);
        }
    }
}

void PhysicsWorld::Impl::update_pairs() {
    VOXEL_PROFILE_ZONE("update pairs");
    constexpr std::size_t grain = 64;
    const std::size_t moved = broad_phase.moved_count();
    const std::size_t blocks = (moved + grain - 1) / grain;
    if (pair_candidates.size() < blocks) {
        pair_candidates.resize(blocks);
    }
    for (std::size_t block = 0; block < blocks; ++block) {
        pair_candidates[block].clear();
    }
    parallel_for(moved, grain, [&](std::size_t begin, std::size_t end) {
        std::vector<ProxyPair>& found = pair_candidates[begin / grain];
        broad_phase.query_moved(
            begin, end, [&](BroadPhase::ProxyId a, BroadPhase::ProxyId b) {
                const std::uint64_t key =
                    pair_key({broad_phase.shape(a), broad_phase.shape(b)});
                if (!contact_index.contains(key)) {
                    found.push_back({a, b, key});
                }
            });
    });
    for (std::size_t block = 0; block < blocks; ++block) {
        for (const ProxyPair& pair : pair_candidates[block]) {
            if (!contact_index.contains(pair.key)) {
                static_cast<void>(create_contact(pair));
            }
        }
    }
    broad_phase.clear_moves();
}

void PhysicsWorld::Impl::collide(PhysicsStats& stats) {
    VOXEL_PROFILE_ZONE("collide boxes");
    const CollisionTolerances tolerances{speculative_distance(),
                                         settings.linear_slop};
    collide_ids.clear();
    for (std::size_t word = 0; word < awake_bits.size(); ++word) {
        std::uint64_t bits = awake_bits[word];
        while (bits != 0U) {
            collide_ids.push_back(static_cast<std::uint32_t>(
                word * 64U + static_cast<unsigned>(std::countr_zero(bits))));
            bits &= bits - 1U;
        }
    }
    std::atomic<std::uint32_t> recycled{0};

    constexpr std::size_t grain = 128;
    const std::size_t blocks = (collide_ids.size() + grain - 1) / grain;
    if (changed_blocks.size() < blocks) {
        changed_blocks.resize(blocks);
    }
    for (std::size_t block = 0; block < blocks; ++block) {
        changed_blocks[block].clear();
    }
    parallel_for(
        collide_ids.size(), grain, [&](std::size_t begin, std::size_t end) {
            std::vector<std::uint32_t>& changed = changed_blocks[begin / grain];
            std::uint32_t reused = 0;
            for (std::size_t i = begin; i < end; ++i) {
                const std::uint32_t id = collide_ids[i];
                Contact& contact = contacts[id];
                if (!overlaps(broad_phase.fat_aabb(contact.proxy_a),
                              broad_phase.fat_aabb(contact.proxy_b))) {
                    contact.touching = false;
                    changed.push_back((id << 1U) | 1U);
                    continue;
                }
                const ContactPoses poses{pose_of(contact.shape_a),
                                         pose_of(contact.shape_b)};
                if (settings.contact_recycling_enabled &&
                    try_recycle_contact(contact, poses, tolerances)) {
                    ++reused;
                } else {
                    collide_boxes(poses.a, poses.b, tolerances,
                                  contact.manifold);
                    cache_contact(contact, poses);
                }
                contact.touching = contact.manifold.point_count > 0;
                const PhysicsMaterial& material_a =
                    shape_of(contact.shape_a).material;
                const PhysicsMaterial& material_b =
                    shape_of(contact.shape_b).material;
                contact.friction =
                    std::sqrt(material_a.friction * material_b.friction);
                contact.restitution =
                    std::max(material_a.restitution, material_b.restitution);
                contact.rolling_resistance =
                    std::max(material_a.rolling_resistance,
                             material_b.rolling_resistance);
                if (contact.touching != contact.linked) {
                    changed.push_back(id << 1U);
                }
            }
            recycled.fetch_add(reused, std::memory_order_relaxed);
        });
    stats.recycled_contacts += recycled.load(std::memory_order_relaxed);

    changed_ids.clear();
    for (std::size_t block = 0; block < blocks; ++block) {
        changed_ids.insert(changed_ids.end(), changed_blocks[block].begin(),
                           changed_blocks[block].end());
    }
    std::ranges::sort(changed_ids);
    SectionTimer timer(timings.state_ms);
    process_contact_changes();
}

void PhysicsWorld::Impl::process_contact_changes() {
    ended_events.clear();
    for (const std::uint32_t encoded : changed_ids) {
        const std::uint32_t id = encoded >> 1U;
        Contact& contact = contacts[id];
        if (!contact.alive) {
            continue;
        }
        if ((encoded & 1U) != 0U) {
            if (contact.linked) {
                ended_events.push_back(make_contact_event(contact, false));
            }
            destroy_contact(id, false);
        } else if (contact.touching && !contact.linked) {
            link_contact(id);
            list_remove(awake_contacts, id);
            graph_add(id);
        } else if (!contact.touching && contact.linked) {
            ended_events.push_back(make_contact_event(contact, false));
            contact.was_touching = false;
            unlink_contact(id);
            graph_remove(id);
            awake_add(id);
        }
    }
}

PhysicsWorld::PhysicsWorld() : impl_{std::make_unique<Impl>()} {
    impl_->sleeping_sets.emplace_back();
}

PhysicsWorld::~PhysicsWorld() = default;

PhysicsWorld::PhysicsWorld(PhysicsWorld&&) noexcept = default;

PhysicsWorld& PhysicsWorld::operator=(PhysicsWorld&&) noexcept = default;

RigidBodyHandle PhysicsWorld::create_rigid_body() {
    return impl_->create_body();
}

RigidBody& PhysicsWorld::rigid_body(RigidBodyHandle handle) {
    return impl_->rigid_bodies.at(handle);
}

const RigidBody& PhysicsWorld::rigid_body(RigidBodyHandle handle) const {
    return impl_->rigid_bodies.at(handle);
}

bool PhysicsWorld::has_rigid_body(RigidBodyHandle handle) const noexcept {
    return impl_->rigid_bodies.contains(handle);
}

void PhysicsWorld::destroy_rigid_body(RigidBodyHandle handle) {
    if (!impl_->rigid_bodies.contains(handle)) {
        throw std::out_of_range{"Handle does not refer to a live object"};
    }
    impl_->destroy_body(handle);
}

std::span<const RigidBodyHandle> PhysicsWorld::rigid_bodies() const noexcept {
    return impl_->rigid_bodies.handles();
}

StaticBodyHandle PhysicsWorld::create_static_body() {
    return impl_->static_bodies.emplace();
}

StaticBody& PhysicsWorld::static_body(StaticBodyHandle handle) {
    return impl_->static_bodies.at(handle);
}

const StaticBody& PhysicsWorld::static_body(StaticBodyHandle handle) const {
    return impl_->static_bodies.at(handle);
}

bool PhysicsWorld::has_static_body(StaticBodyHandle handle) const noexcept {
    return impl_->static_bodies.contains(handle);
}

void PhysicsWorld::destroy_static_body(StaticBodyHandle handle) {
    impl_->static_bodies.erase(handle);
    impl_->remove_contacts_of(handle);
    if (handle.index < impl_->static_proxies.size()) {
        impl_->destroy_proxies(impl_->static_proxies[handle.index]);
    }
}

std::span<const StaticBodyHandle> PhysicsWorld::static_bodies() const noexcept {
    return impl_->static_bodies.handles();
}

void PhysicsWorld::set_settings(const PhysicsSettings& settings) noexcept {
    impl_->settings = settings;
    impl_->settings.substeps = std::max(settings.substeps, 1U);
    impl_->settings.max_steps_per_frame =
        std::max(settings.max_steps_per_frame, 1U);
    impl_->settings.fixed_step_seconds =
        std::max(settings.fixed_step_seconds, 1e-5F);
    impl_->contact_solver.set_lane_preference(settings.simd_lanes);
}

const PhysicsSettings& PhysicsWorld::settings() const noexcept {
    return impl_->settings;
}

void PhysicsWorld::set_gravity(Vec3 gravity) noexcept {
    impl_->settings.gravity = gravity;
}

Vec3 PhysicsWorld::gravity() const noexcept {
    return impl_->settings.gravity;
}

PhysicsDebug& PhysicsWorld::debug() noexcept {
    return impl_->debug;
}

const PhysicsDebug& PhysicsWorld::debug() const noexcept {
    return impl_->debug;
}

std::optional<RayCastHit>
PhysicsWorld::Impl::ray_cast(const RayCastQuery& query) const {
    std::optional<RayCastHit> closest;
    ShapeRef closest_ref{};
    float closest_fraction = 1.0F;
    broad_phase.ray_cast(
        query.origin, query.translation, closest_fraction,
        [&](ShapeRef ref, float) {
            const BoxRayCastHit candidate =
                ray_cast_box(query, pose_of(ref), closest_fraction);
            if (!candidate.hit) {
                return closest_fraction;
            }
            const bool nearer = candidate.fraction < closest_fraction;
            const bool ordered_tie =
                candidate.fraction == closest_fraction && closest.has_value() &&
                pack_shape_ref(ref) < pack_shape_ref(closest_ref);
            if (!closest.has_value() || nearer || ordered_tie) {
                closest_fraction = candidate.fraction;
                closest_ref = ref;
                closest = RayCastHit{ref.rigid,        ref.fixed,
                                     ref.shape,        candidate.position,
                                     candidate.normal, candidate.fraction};
            }
            return closest_fraction;
        });
    return closest;
}

std::optional<ShapeCastHit>
PhysicsWorld::Impl::shape_cast(const ShapeCastQuery& query) const {
    const CollisionTolerances tolerances{speculative_distance(),
                                         settings.linear_slop};
    const BoxPose moving{query.half_extents, query.from.origin,
                         query.from.basis};
    const BoxPose swept_end{query.half_extents,
                            query.from.origin + query.translation,
                            query.from.basis};
    const Aabb bounds = grow(merge(box_aabb(moving), box_aabb(swept_end)),
                             speculative_distance());

    std::optional<ShapeCastHit> closest;
    ShapeRef closest_ref{};
    float closest_fraction = query.max_fraction;
    broad_phase.query(bounds, [&](ShapeRef ref) {
        if (excluded(ref, query.exclude_rigid_body,
                     query.exclude_static_body)) {
            return true;
        }
        const BoxShapeCastHit candidate =
            shape_cast_box(moving, query.translation, pose_of(ref), tolerances,
                           query.max_fraction);
        if (!candidate.hit) {
            return true;
        }
        const bool nearer = candidate.fraction < closest_fraction;
        const bool ordered_tie =
            candidate.fraction == closest_fraction && closest.has_value() &&
            pack_shape_ref(ref) < pack_shape_ref(closest_ref);
        if (!closest.has_value() || nearer || ordered_tie) {
            closest_fraction = candidate.fraction;
            closest_ref = ref;
            closest = ShapeCastHit{ref.rigid,
                                   ref.fixed,
                                   ref.shape,
                                   candidate.position,
                                   candidate.normal,
                                   candidate.fraction,
                                   candidate.initial_overlap};
        }
        return true;
    });
    return closest;
}

std::size_t
PhysicsWorld::Impl::shape_overlap(const ShapeOverlapQuery& query,
                                  std::span<ShapeOverlapContact> out) const {
    const CollisionTolerances tolerances{speculative_distance(),
                                         settings.linear_slop};
    const BoxPose moving{query.half_extents, query.at.origin, query.at.basis};
    const Aabb bounds = grow(box_aabb(moving), speculative_distance());

    std::array<ShapeRef, max_overlap_candidates> candidates{};
    std::size_t candidate_count = 0;
    broad_phase.query(bounds, [&](ShapeRef ref) {
        if (excluded(ref, query.exclude_rigid_body,
                     query.exclude_static_body)) {
            return true;
        }
        const std::uint32_t key = pack_shape_ref(ref);
        if (candidate_count == candidates.size() &&
            key >= pack_shape_ref(candidates[candidate_count - 1])) {
            return true;
        }
        std::size_t position = candidate_count;
        if (candidate_count < candidates.size()) {
            ++candidate_count;
        }
        while (position > 0 && pack_shape_ref(candidates[position - 1]) > key) {
            candidates[position] = candidates[position - 1];
            --position;
        }
        candidates[position] = ref;
        return true;
    });

    std::size_t count = 0;
    for (std::size_t i = 0; i < candidate_count && count < out.size(); ++i) {
        const ShapeRef ref = candidates[i];
        Manifold manifold{};
        collide_boxes(moving, pose_of(ref), tolerances, manifold);
        for (std::uint32_t point = 0;
             point < manifold.point_count && count < out.size(); ++point) {
            const float separation = manifold.points[point].separation;
            if (separation >= 0.0F) {
                continue;
            }
            out[count] = ShapeOverlapContact{
                ref.rigid,        ref.fixed,
                ref.shape,        manifold.points[point].point,
                -manifold.normal, -separation};
            ++count;
        }
    }
    return count;
}

std::optional<ShapeCastHit>
PhysicsWorld::shape_cast(const ShapeCastQuery& query) {
    const bool valid_from =
        is_finite(query.from.origin) && is_finite(query.from.basis);
    const bool valid_translation =
        is_finite(query.translation) &&
        dot(query.translation, query.translation) > 0.0F;
    const bool valid_fraction =
        std::isfinite(query.max_fraction) && query.max_fraction > 0.0F;
    if (!valid_from || !valid_translation || !valid_fraction ||
        !valid_query_extents(query.half_extents)) {
        return std::nullopt;
    }
    ShapeCastQuery clamped = query;
    clamped.max_fraction = std::min(query.max_fraction, 1.0F);
    impl_->prepare_queries();
    return impl_->shape_cast(clamped);
}

std::size_t PhysicsWorld::shape_overlap(const ShapeOverlapQuery& query,
                                        std::span<ShapeOverlapContact> out) {
    if (out.empty() || !is_finite(query.at.origin) ||
        !is_finite(query.at.basis) ||
        !valid_query_extents(query.half_extents)) {
        return 0;
    }
    impl_->prepare_queries();
    return impl_->shape_overlap(query, out);
}

std::optional<RayCastHit> PhysicsWorld::ray_cast(const RayCastQuery& query) {
    const bool valid_origin = std::isfinite(query.origin.x) &&
                              std::isfinite(query.origin.y) &&
                              std::isfinite(query.origin.z);
    const bool valid_translation =
        std::isfinite(query.translation.x) &&
        std::isfinite(query.translation.y) &&
        std::isfinite(query.translation.z) &&
        dot(query.translation, query.translation) > 0.0F;
    if (!valid_origin || !valid_translation) {
        return std::nullopt;
    }
    impl_->prepare_queries();
    return impl_->ray_cast(query);
}

void PhysicsWorld::Impl::apply_continuous() {
    VOXEL_PROFILE_ZONE("continuous collision");
    const CollisionTolerances tolerances{speculative_distance(),
                                         settings.linear_slop};
    const float margin = speculative_distance();

    const auto retreat = [&](std::size_t index, float earliest) {
        RigidBody& body = *active_bodies[index].body;
        BodyDelta& delta = deltas[index];
        const Vec3 correction = delta.position * (earliest - 1.0F);
        PhysicsWorldAccess::set_pose(
            body, body.world_center_of_mass() + correction, body.rotation());
        delta.position = delta.position * earliest;
    };
    const auto static_hit = [&](std::size_t index, float earliest) {
        const RigidBody& body = *active_bodies[index].body;
        const Vec3 travel = deltas[index].position;
        for (ShapeIndex i = 0; i < body.shape_count(); ++i) {
            const BoxPose end_pose = world_pose(body.transform(), body.box(i));
            BoxPose start_pose = end_pose;
            start_pose.center = end_pose.center - travel;
            const Aabb bounds =
                grow(merge(box_aabb(start_pose), box_aabb(end_pose)), margin);
            broad_phase.query_static(bounds, [&](ShapeRef ref) {
                const BoxShapeCastHit cast = shape_cast_box(
                    start_pose, travel, pose_of(ref), tolerances, earliest);
                if (cast.hit && !cast.initial_overlap &&
                    cast.fraction < earliest) {
                    earliest = cast.fraction;
                }
                return true;
            });
        }
        return earliest;
    };
    const auto fast = [&](std::size_t index) {
        const RigidBody& body = *active_bodies[index].body;
        return length(deltas[index].position) >
               fast_travel_fraction * PhysicsWorldAccess::min_extent(body);
    };

    const std::size_t count = active_bodies.size();
    const std::size_t grain = 64;
    const std::size_t blocks = (count + grain - 1) / grain;
    if (changed_blocks.size() < blocks) {
        changed_blocks.resize(blocks);
    }
    for (std::size_t block = 0; block < blocks; ++block) {
        changed_blocks[block].clear();
    }
    parallel_for(count, grain, [&](std::size_t begin, std::size_t end) {
        std::vector<std::uint32_t>& bullets_found =
            changed_blocks[begin / grain];
        for (std::size_t index = begin; index < end; ++index) {
            if (!fast(index)) {
                continue;
            }
            if (active_bodies[index].body->bullet()) {
                bullets_found.push_back(static_cast<std::uint32_t>(index));
                continue;
            }
            const float earliest = static_hit(index, 1.0F);
            if (earliest < 1.0F) {
                retreat(index, earliest);
            }
        }
    });

    bullet_indices.clear();
    for (std::size_t block = 0; block < blocks; ++block) {
        bullet_indices.insert(bullet_indices.end(),
                              changed_blocks[block].begin(),
                              changed_blocks[block].end());
    }
    if (bullet_indices.empty()) {
        return;
    }
    travel_snapshot.resize(count);
    for (std::size_t index = 0; index < count; ++index) {
        travel_snapshot[index] = deltas[index].position;
    }
    bullet_hits.assign(bullet_indices.size(), 1.0F);
    parallel_for(
        bullet_indices.size(), 8, [&](std::size_t begin, std::size_t end) {
            for (std::size_t k = begin; k < end; ++k) {
                const std::size_t index = bullet_indices[k];
                const ActiveBody& active = active_bodies[index];
                const RigidBody& body = *active.body;
                const RigidBodyHandle self = bodies[active.slot].handle;
                const Vec3 travel = travel_snapshot[index];
                float earliest = static_hit(index, 1.0F);
                for (ShapeIndex i = 0; i < body.shape_count(); ++i) {
                    const BoxPose end_pose =
                        world_pose(body.transform(), body.box(i));
                    BoxPose start_pose = end_pose;
                    start_pose.center = end_pose.center - travel;
                    const Aabb bounds =
                        grow(merge(box_aabb(start_pose), box_aabb(end_pose)),
                             margin);
                    broad_phase.query_dynamic(bounds, [&](ShapeRef ref) {
                        if (ref.rigid == self) {
                            return true;
                        }
                        const BodyRecord& other = bodies[ref.rigid.index];
                        const Vec3 other_travel =
                            other.set == awake_set
                                ? travel_snapshot[body_local[ref.rigid.index]]
                                : Vec3{};
                        BoxPose target = pose_of(ref);
                        target.center = target.center - other_travel;
                        const BoxShapeCastHit cast =
                            shape_cast_box(start_pose, travel - other_travel,
                                           target, tolerances, earliest);
                        if (cast.hit && !cast.initial_overlap &&
                            cast.fraction < earliest) {
                            earliest = cast.fraction;
                        }
                        return true;
                    });
                }
                bullet_hits[k] = earliest;
            }
        });
    for (std::size_t k = 0; k < bullet_indices.size(); ++k) {
        if (bullet_hits[k] < 1.0F) {
            retreat(bullet_indices[k], bullet_hits[k]);
        }
    }
}

void PhysicsWorld::Impl::collect_contact_events() {
    VOXEL_PROFILE_ZONE("contact events");
    touching_ids.clear();
    for (std::uint32_t color = 0; color < graph_color_count; ++color) {
        const std::span<const std::uint32_t> list = graph.contacts(color);
        touching_ids.insert(touching_ids.end(), list.begin(), list.end());
    }
    const std::size_t total = touching_ids.size();
    const std::size_t grain =
        worth_splitting(total, 512) ? 512 : std::max<std::size_t>(total, 1);
    const std::size_t blocks = (total + grain - 1) / grain;
    if (event_blocks.size() < blocks) {
        event_blocks.resize(blocks);
    }
    parallel_for(total, grain, [&](std::size_t begin, std::size_t end) {
        EventBlock& block = event_blocks[begin / grain];
        block.events.clear();
        block.impacts.clear();
        for (std::size_t index = begin; index < end; ++index) {
            Contact& contact = contacts[touching_ids[index]];
            block.events.push_back(make_contact_event(contact, false));
            contact.was_touching = true;
            for (std::uint32_t i = 0; i < contact.manifold.point_count; ++i) {
                const ManifoldPoint& point = contact.manifold.points[i];
                if (point.peak_normal_impulse > 0.0F) {
                    block.impacts.push_back(
                        ImpactSample{contact.shape_a, contact.shape_b,
                                     point.point, contact.manifold.normal,
                                     std::max(-point.relative_velocity, 0.0F),
                                     point.peak_normal_impulse});
                }
            }
        }
    });
    contact_events.clear();
    impacts.clear();
    contact_events.insert(contact_events.end(), ended_events.begin(),
                          ended_events.end());
    for (std::size_t block = 0; block < blocks; ++block) {
        contact_events.insert(contact_events.end(),
                              event_blocks[block].events.begin(),
                              event_blocks[block].events.end());
        impacts.insert(impacts.end(), event_blocks[block].impacts.begin(),
                       event_blocks[block].impacts.end());
    }
    for (const SleepingSet& set : sleeping_sets) {
        contact_events.insert(contact_events.end(), set.events.begin(),
                              set.events.end());
    }
}

void PhysicsWorld::step() {
    VOXEL_PROFILE_ZONE("rigid body step");
    Impl& impl = *impl_;
    const PhysicsSettings& settings = impl.settings;
    StepTime time{};
    time.dt = settings.fixed_step_seconds;
    time.inv_dt = 1.0F / time.dt;
    time.h = time.dt / static_cast<float>(settings.substeps);

    PhysicsStats stats{};
    for (const StaticBodyHandle handle : impl.static_bodies.handles()) {
        if (impl.static_bodies.at(handle).simulated()) {
            ++stats.static_bodies;
        }
    }

    impl.timings = StepTimings{};
    SectionTimer step_timer(impl.timings.step_ms);
    {
        SectionTimer timer(impl.timings.broad_phase_ms);
        impl.process_body_changes();
        stats.awake_bodies =
            static_cast<std::uint32_t>(impl.awake_bodies.size());
        stats.sleeping_bodies = impl.sleeping_body_count;
        stats.inactive_bodies = static_cast<std::uint32_t>(
            impl.rigid_bodies.size() - stats.awake_bodies -
            stats.sleeping_bodies);
        impl.sync_static_bodies(time);
        impl.refresh_proxy_bounds();
    }
    {
        SectionTimer timer(impl.timings.pairs_ms);
        impl.update_pairs();
    }
    {
        SectionTimer timer(impl.timings.collide_ms);
        impl.collide(stats);
    }
    impl.split_pending_island();

    SolverInputs inputs{};
    SolverContext& context = inputs.context;
    context.dt = time.dt;
    context.inv_dt = time.inv_dt;
    context.h = time.h;
    context.inv_h = 1.0F / time.h;
    context.substeps = settings.substeps;
    context.gravity = settings.gravity;
    const float contact_hertz =
        std::min(settings.contact_hertz, 0.125F * context.inv_h);
    context.contact_softness = make_softness(
        SoftnessParams{contact_hertz, settings.contact_damping_ratio, time.h});
    context.static_softness = make_softness(SoftnessParams{
        2.0F * contact_hertz, 0.5F * settings.contact_damping_ratio, time.h});
    context.push_out_speed = settings.contact_push_out_speed;
    context.restitution_threshold = settings.restitution_threshold;
    context.linear_slop = settings.linear_slop;

    impl.active_bodies.clear();
    impl.body_local.resize(impl.bodies.size());
    for (std::uint32_t index = 0; index < impl.awake_bodies.size(); ++index) {
        const std::uint32_t slot = impl.awake_bodies[index];
        impl.active_bodies.push_back(
            {&impl.rigid_bodies.at(impl.bodies[slot].handle), slot});
        impl.body_local[slot] = index;
    }
    impl.deltas.assign(impl.awake_bodies.size(), BodyDelta{});
    for (std::uint32_t color = 0; color < graph_color_count; ++color) {
        impl.color_lists[color] = impl.graph.contacts(color);
    }
    inputs.contacts = impl.contacts;
    inputs.colors = impl.color_lists;
    inputs.body_local = impl.body_local;
    inputs.active_bodies = impl.active_bodies;
    inputs.static_motions = impl.static_motions;
    inputs.deltas = impl.deltas;
    inputs.pool = impl.pool();
    impl.contact_solver.solve(inputs);
    stats.contact_colors = impl.graph.used_colors();
    stats.solver_lanes = impl.contact_solver.lanes();
    stats.overflow_contacts =
        static_cast<std::uint32_t>(impl.graph.contacts(overflow_color).size());
    impl.timings.prepare_ms = impl.contact_solver.timings().prepare_ms;
    impl.timings.solve_ms = impl.contact_solver.timings().iterate_ms;
    impl.timings.store_ms = impl.contact_solver.timings().store_ms;
    std::optional<SectionTimer> finish_timer(impl.timings.finish_ms);
    if (settings.continuous_enabled) {
        SectionTimer timer(impl.timings.continuous_ms);
        impl.apply_continuous();
    }
    impl.collect_contact_events();
    finish_timer.reset();
    {
        SectionTimer timer(impl.timings.sleep_ms);
        impl.finalize_sleep(time, stats);
    }

    for (const ActiveBody& active : impl.active_bodies) {
        PhysicsWorldAccess::clear_applied_forces(*active.body);
    }

    stats.broad_phase_pairs = static_cast<std::uint32_t>(
        impl.contacts.size() - impl.free_contacts.size());
    stats.touching_contacts =
        static_cast<std::uint32_t>(impl.graph.size()) + impl.sleeping_touching;
    stats.contact_points = impl.sleeping_points;
    for (const std::uint32_t id : impl.touching_ids) {
        if (impl.contacts[id].set == awake_set) {
            stats.contact_points += impl.contacts[id].manifold.point_count;
        }
    }
    impl.stats = stats;
    ++impl.step_index;
#ifndef NDEBUG
    impl.validate();
#endif
}

std::span<const PhysicsContactEvent>
PhysicsWorld::contact_events() const noexcept {
    return impl_->contact_events;
}

const PhysicsStats& PhysicsWorld::stats() const noexcept {
    return impl_->stats;
}

std::uint64_t PhysicsWorld::step_index() const noexcept {
    return impl_->step_index;
}

} // namespace voxel
