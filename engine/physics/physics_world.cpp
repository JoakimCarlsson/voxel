#include "core/profiling.hpp"
#include "physics/body_access.hpp"
#include "physics/contact_recycle.hpp"
#include "physics/physics_world_impl.hpp"

#include <algorithm>
#include <array>
#include <atomic>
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

[[nodiscard]] bool is_finite(Vec3 v) noexcept {
    return std::isfinite(v.x) && std::isfinite(v.y) && std::isfinite(v.z);
}

[[nodiscard]] bool is_finite(const Basis& basis) noexcept {
    return is_finite(basis.x) && is_finite(basis.y) && is_finite(basis.z);
}

[[nodiscard]] bool valid_query_extents(Vec3 half_extents) noexcept {
    return is_finite(half_extents) && half_extents.x >= min_box_half_extent &&
           half_extents.y >= min_box_half_extent &&
           half_extents.z >= min_box_half_extent;
}

[[nodiscard]] PhysicsContactEvent make_contact_event(const Contact& contact,
                                                     bool persisted) noexcept {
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

[[nodiscard]] float shape_margin(const BoxShape& shape) noexcept {
    const float extent = std::max(
        {shape.half_extents.x, shape.half_extents.y, shape.half_extents.z});
    return std::min(max_aabb_margin, aabb_margin_fraction * 2.0F * extent);
}

class SectionTimer {
  public:
    explicit SectionTimer(double& sink) noexcept
        : sink_(sink), start_(std::chrono::steady_clock::now()) {}
    ~SectionTimer() {
        sink_ += std::chrono::duration<double, std::milli>(
                     std::chrono::steady_clock::now() - start_)
                     .count();
    }
    SectionTimer(const SectionTimer&) = delete;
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
    contacts_dirty = true;
    for (const BroadPhase::ProxyId proxy : entry.proxies) {
        broad_phase.destroy_proxy(proxy);
    }
    entry.proxies.clear();
    entry.shape_generation = 0;
}

void PhysicsWorld::Impl::place_contact(std::uint32_t index) {
    const Contact& contact = contacts[index];
    contact_index[pair_key({contact.shape_a, contact.shape_b})] = index;
}

void PhysicsWorld::Impl::add_contact(const Contact& contact) {
    contacts_dirty = true;
    contacts.push_back(contact);
    const auto last = static_cast<std::uint32_t>(contacts.size() - 1);
    if (awake_count != last) {
        std::swap(contacts[awake_count], contacts[last]);
        place_contact(last);
    }
    place_contact(awake_count);
    ++awake_count;
}

void PhysicsWorld::Impl::remove_contact(std::uint32_t index) {
    contacts_dirty = true;
    const Contact& removed = contacts[index];
    contact_index.erase(pair_key({removed.shape_a, removed.shape_b}));
    std::uint32_t hole = index;
    partition_dirty = partition_dirty || index >= awake_count;
    if (index < awake_count) {
        const std::uint32_t last_awake = awake_count - 1;
        if (index != last_awake) {
            contacts[index] = contacts[last_awake];
            place_contact(index);
        }
        --awake_count;
        hole = last_awake;
    }
    const auto last = static_cast<std::uint32_t>(contacts.size() - 1);
    if (hole != last) {
        contacts[hole] = contacts[last];
        place_contact(hole);
    }
    contacts.pop_back();
}

bool PhysicsWorld::Impl::contact_asleep(const Contact& contact) const {
    const RigidBody& body_a = rigid_bodies.at(contact.shape_a.rigid);
    if (!body_a.sleeping()) {
        return false;
    }
    if (!contact.shape_b.is_static()) {
        return rigid_bodies.at(contact.shape_b.rigid).sleeping();
    }
    const StaticBody* fixed = static_bodies.find(contact.shape_b.fixed);
    return fixed == nullptr || !fixed->kinematic();
}

void PhysicsWorld::Impl::sync_sleep_partition() {
    const auto handles = rigid_bodies.handles();
    std::uint32_t slot_count = 0;
    for (const RigidBodyHandle handle : handles) {
        slot_count = std::max(slot_count, handle.index + 1);
    }
    bool changed = sleep_snapshot.size() != slot_count;
    sleep_snapshot.resize(slot_count, 0U);
    for (const RigidBodyHandle handle : handles) {
        const std::uint8_t asleep =
            rigid_bodies.at(handle).sleeping() ? 1U : 0U;
        if (sleep_snapshot[handle.index] != asleep) {
            sleep_snapshot[handle.index] = asleep;
            changed = true;
        }
    }
    if (!changed && !partition_dirty) {
        return;
    }
    partition_dirty = false;

    std::size_t front = 0;
    std::size_t back = contacts.size();
    while (front < back) {
        if (!contact_asleep(contacts[front])) {
            ++front;
            continue;
        }
        --back;
        while (back > front && contact_asleep(contacts[back])) {
            --back;
        }
        if (back == front) {
            break;
        }
        std::swap(contacts[front], contacts[back]);
        ++front;
    }
    awake_count = static_cast<std::uint32_t>(front);
    for (std::uint32_t i = 0; i < contacts.size(); ++i) {
        place_contact(i);
    }

    tail_events.clear();
    tail_touching = 0;
    tail_points = 0;
    tail_islands.reset(slot_count);
    for (std::size_t i = awake_count; i < contacts.size(); ++i) {
        const Contact& contact = contacts[i];
        if (!contact.touching) {
            continue;
        }
        ++tail_touching;
        tail_points += contact.manifold.point_count;
        tail_events.push_back(make_contact_event(contact, true));
        if (!contact.shape_b.is_static()) {
            tail_islands.link(contact.shape_a.rigid.index,
                              contact.shape_b.rigid.index);
        }
    }
}

void PhysicsWorld::Impl::wake_neighbours(std::uint32_t index) noexcept {
    const Contact& contact = contacts[index];
    if (RigidBody* body = rigid_bodies.find(contact.shape_a.rigid);
        body != nullptr && body->simulated()) {
        body->set_sleeping(false);
    }
    if (!contact.shape_b.is_static()) {
        if (RigidBody* body = rigid_bodies.find(contact.shape_b.rigid);
            body != nullptr && body->simulated()) {
            body->set_sleeping(false);
        }
    }
}

void PhysicsWorld::Impl::remove_contacts_of(RigidBodyHandle handle) {
    for (std::uint32_t i = 0; i < contacts.size();) {
        const Contact& contact = contacts[i];
        if (contact.shape_a.rigid == handle ||
            (!contact.shape_b.is_static() && contact.shape_b.rigid == handle)) {
            wake_neighbours(i);
            remove_contact(i);
        } else {
            ++i;
        }
    }
}

void PhysicsWorld::Impl::remove_contacts_of(StaticBodyHandle handle) {
    for (std::uint32_t i = 0; i < contacts.size();) {
        const Contact& contact = contacts[i];
        if (contact.shape_b.is_static() && contact.shape_b.fixed == handle) {
            wake_neighbours(i);
            remove_contact(i);
        } else {
            ++i;
        }
    }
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

bool PhysicsWorld::Impl::kinematic_moving() const {
    return std::ranges::any_of(
        static_bodies.handles(), [this](StaticBodyHandle handle) {
            const StaticBody& body = static_bodies.at(handle);
            return body.kinematic() && body.simulated() && body.moving();
        });
}

void PhysicsWorld::Impl::wake_kinematic_contacts() noexcept {
    for (std::uint32_t index = 0; index < awake_count; ++index) {
        const Contact& contact = contacts[index];
        if (!contact.shape_b.is_static()) {
            continue;
        }
        const StaticBody* body = static_bodies.find(contact.shape_b.fixed);
        if (body == nullptr || !body->kinematic() || !body->moving()) {
            continue;
        }
        RigidBody* rigid = rigid_bodies.find(contact.shape_a.rigid);
        if (rigid != nullptr && rigid->sleeping()) {
            rigid->set_sleeping(false);
        }
    }
}

void PhysicsWorld::Impl::update_broad_phase() {
    VOXEL_PROFILE_ZONE("update broad phase");
    for (const StaticBodyHandle handle : static_bodies.handles()) {
        StaticBody& body = static_bodies.at(handle);
        sync_static_proxies(handle, body);
        if (body.kinematic() && body.simulated()) {
            move_static_proxies(handle, body);
        }
    }
    for (const RigidBodyHandle handle : rigid_bodies.handles()) {
        sync_rigid_proxies(handle, rigid_bodies.at(handle));
    }
    refresh_proxy_bounds();
}

void PhysicsWorld::Impl::refresh_proxy_bounds() {
    const float speculative = speculative_distance();
    const auto handles = rigid_bodies.handles();
    if (handles.empty()) {
        return;
    }
    constexpr std::size_t grain = 256;
    const std::size_t blocks = (handles.size() + grain - 1) / grain;
    if (proxy_moves.size() < blocks) {
        proxy_moves.resize(blocks);
    }
    for (std::size_t block = 0; block < blocks; ++block) {
        proxy_moves[block].clear();
    }
    const auto refresh = [&](std::size_t begin, std::size_t end) {
        std::vector<ProxyMove>& moves = proxy_moves[begin / grain];
        for (std::size_t index = begin; index < end; ++index) {
            const RigidBodyHandle handle = handles[index];
            const RigidBody& body = rigid_bodies.at(handle);
            if (body.sleeping() || !body.simulated()) {
                continue;
            }
            const BodyProxies& entry = rigid_proxies[handle.index];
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
    if (awake_hint >= 2 * grain) {
        parallel_for(handles.size(), grain, refresh);
    } else {
        refresh(0, handles.size());
    }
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
            if (contact_index.contains(pair.key)) {
                continue;
            }
            Contact contact{};
            contact.shape_a = broad_phase.shape(pair.a);
            contact.shape_b = broad_phase.shape(pair.b);
            contact.proxy_a = pair.a;
            contact.proxy_b = pair.b;
            add_contact(contact);
        }
    }
    broad_phase.clear_moves();
}

void PhysicsWorld::Impl::prune_contacts() {
    contact_flags.resize(awake_count);
    parallel_for(awake_count, 1024, [&](std::size_t begin, std::size_t end) {
        for (std::size_t i = begin; i < end; ++i) {
            const Contact& contact = contacts[i];
            contact_flags[i] = overlaps(broad_phase.fat_aabb(contact.proxy_a),
                                        broad_phase.fat_aabb(contact.proxy_b))
                                   ? 0U
                                   : 1U;
        }
    });
    for (std::uint32_t i = 0; i < awake_count;) {
        if (contact_flags[i] != 0U) {
            contact_flags[i] = contact_flags[awake_count - 1];
            remove_contact(i);
        } else {
            ++i;
        }
    }
}

void PhysicsWorld::Impl::collide(PhysicsStats& stats) {
    VOXEL_PROFILE_ZONE("collide boxes");
    const CollisionTolerances tolerances{speculative_distance(),
                                         settings.linear_slop};
    contact_flags.assign(awake_count, 0U);
    std::atomic<std::uint32_t> recycled{0};

    const auto skips = [&](const Contact& contact) {
        const RigidBody& body_a = rigid_bodies.at(contact.shape_a.rigid);
        const bool b_static = contact.shape_b.is_static();
        const bool b_sleeping =
            !b_static && rigid_bodies.at(contact.shape_b.rigid).sleeping();
        return body_a.sleeping() && (b_static || b_sleeping);
    };
    const auto narrow_phase = [&](Contact& contact) {
        const ContactPoses poses{pose_of(contact.shape_a),
                                 pose_of(contact.shape_b)};
        bool reused = false;
        if (settings.contact_recycling_enabled &&
            try_recycle_contact(contact, poses, tolerances)) {
            reused = true;
        } else {
            collide_boxes(poses.a, poses.b, tolerances, contact.manifold);
            cache_contact(contact, poses);
        }
        contact.touching = contact.manifold.point_count > 0;
        contact.solve = contact.touching;
        const PhysicsMaterial& material_a = shape_of(contact.shape_a).material;
        const PhysicsMaterial& material_b = shape_of(contact.shape_b).material;
        contact.friction = std::sqrt(material_a.friction * material_b.friction);
        contact.restitution =
            std::max(material_a.restitution, material_b.restitution);
        contact.rolling_resistance = std::max(material_a.rolling_resistance,
                                              material_b.rolling_resistance);
        return reused;
    };

    parallel_for(awake_count, 128, [&](std::size_t begin, std::size_t end) {
        std::uint32_t reused = 0;
        for (std::size_t i = begin; i < end; ++i) {
            Contact& contact = contacts[i];
            if (skips(contact)) {
                contact.solve = false;
                contact_flags[i] = 1U;
                continue;
            }
            reused += narrow_phase(contact) ? 1U : 0U;
        }
        recycled.fetch_add(reused, std::memory_order_relaxed);
    });
    stats.recycled_contacts += recycled.load(std::memory_order_relaxed);

    const auto wake_pair = [&](const Contact& contact) {
        if (!contact.touching || contact.shape_b.is_static()) {
            return false;
        }
        RigidBody& body_a = rigid_bodies.at(contact.shape_a.rigid);
        RigidBody& body_b = rigid_bodies.at(contact.shape_b.rigid);
        if (body_a.sleeping() == body_b.sleeping()) {
            return false;
        }
        body_a.set_sleeping(false);
        body_b.set_sleeping(false);
        return true;
    };
    bool woke = false;
    for (std::size_t i = 0; i < awake_count; ++i) {
        if (contact_flags[i] == 0U) {
            woke = wake_pair(contacts[i]) || woke;
        }
    }
    while (woke) {
        woke = false;
        for (std::size_t i = 0; i < awake_count; ++i) {
            Contact& contact = contacts[i];
            if (contact_flags[i] != 0U && !skips(contact)) {
                contact_flags[i] = 0U;
                static_cast<void>(narrow_phase(contact));
            }
            if (contact_flags[i] == 0U) {
                woke = wake_pair(contact) || woke;
            }
        }
    }
}

void PhysicsWorld::Impl::update_sleep(StepTime time, PhysicsStats& stats) {
    VOXEL_PROFILE_ZONE("islands and sleep");
    islands = tail_islands;
    islands.reset_missing(deltas.size());
    for (std::uint32_t index = 0; index < awake_count; ++index) {
        const Contact& contact = contacts[index];
        if (!contact.touching || contact.shape_b.is_static()) {
            continue;
        }
        islands.link(contact.shape_a.rigid.index, contact.shape_b.rigid.index);
    }

    island_sleep_time.assign(deltas.size(), std::numeric_limits<float>::max());
    island_can_sleep.assign(deltas.size(), true);
    for (const RigidBodyHandle handle : rigid_bodies.handles()) {
        RigidBody& body = rigid_bodies.at(handle);
        if (!body.simulated()) {
            continue;
        }
        const std::uint32_t island = islands.root(handle.index);
        PhysicsWorldAccess::island(body) = island;
        if (body.sleeping()) {
            PhysicsWorldAccess::sleep_velocity(body) = 0.0F;
            continue;
        }
        const Vec3 extent = PhysicsWorldAccess::max_extent(body);
        const float reach = length(extent);
        const float velocity = length(body.linear_velocity()) +
                               length(body.angular_velocity()) * reach;
        const BodyDelta& delta = deltas[handle.index];
        const Vec3 axis{delta.rotation.x, delta.rotation.y, delta.rotation.z};
        const float angle = 2.0F * length(axis);
        const float moved = length(delta.position) + 2.0F * angle * reach;
        const float sleep_velocity =
            std::max(velocity, 0.5F * time.inv_dt * moved);
        const float angular_sleep_velocity =
            std::max(length(body.angular_velocity()), angle * time.inv_dt);
        PhysicsWorldAccess::sleep_velocity(body) = sleep_velocity;
        float& sleep_time = PhysicsWorldAccess::sleep_time(body);
        if (!settings.sleeping_enabled || !body.can_sleep() ||
            sleep_velocity > settings.sleep_velocity_threshold ||
            angular_sleep_velocity >
                settings.sleep_angular_velocity_threshold) {
            sleep_time = 0.0F;
        } else {
            sleep_time += time.dt;
        }
        island_sleep_time[island] =
            std::min(island_sleep_time[island], sleep_time);
        if (!body.can_sleep()) {
            island_can_sleep[island] = false;
        }
    }

    island_counted.assign(deltas.size(), 0U);
    for (const RigidBodyHandle handle : rigid_bodies.handles()) {
        RigidBody& body = rigid_bodies.at(handle);
        if (!body.simulated()) {
            continue;
        }
        const std::uint32_t island = islands.root(handle.index);
        if (island_counted[island] == 0U) {
            island_counted[island] = 1U;
            ++stats.islands;
        }
        if (body.sleeping()) {
            continue;
        }
        const bool island_sleeps =
            settings.sleeping_enabled && island_can_sleep[island] &&
            island_sleep_time[island] > settings.time_to_sleep;
        if (island_sleeps) {
            body.set_sleeping(true);
        }
    }
}

PhysicsWorld::PhysicsWorld() : impl_{std::make_unique<Impl>()} {}

PhysicsWorld::~PhysicsWorld() = default;

PhysicsWorld::PhysicsWorld(PhysicsWorld&&) noexcept = default;

PhysicsWorld& PhysicsWorld::operator=(PhysicsWorld&&) noexcept = default;

RigidBodyHandle PhysicsWorld::create_rigid_body() {
    return impl_->rigid_bodies.emplace();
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
    impl_->rigid_bodies.erase(handle);
    impl_->remove_contacts_of(handle);
    if (handle.index < impl_->rigid_proxies.size()) {
        impl_->destroy_proxies(impl_->rigid_proxies[handle.index]);
    }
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
    for (const RigidBodyHandle handle : impl_->rigid_bodies.handles()) {
        PhysicsWorldAccess::refresh_mass_properties(
            impl_->rigid_bodies.at(handle));
    }
    impl_->update_broad_phase();
    return impl_->shape_cast(clamped);
}

std::size_t PhysicsWorld::shape_overlap(const ShapeOverlapQuery& query,
                                        std::span<ShapeOverlapContact> out) {
    if (out.empty() || !is_finite(query.at.origin) ||
        !is_finite(query.at.basis) ||
        !valid_query_extents(query.half_extents)) {
        return 0;
    }
    for (const RigidBodyHandle handle : impl_->rigid_bodies.handles()) {
        PhysicsWorldAccess::refresh_mass_properties(
            impl_->rigid_bodies.at(handle));
    }
    impl_->update_broad_phase();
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
    for (const RigidBodyHandle handle : impl_->rigid_bodies.handles()) {
        PhysicsWorldAccess::refresh_mass_properties(
            impl_->rigid_bodies.at(handle));
    }
    impl_->update_broad_phase();
    return impl_->ray_cast(query);
}

void PhysicsWorld::Impl::apply_continuous() {
    VOXEL_PROFILE_ZONE("continuous collision");
    const CollisionTolerances tolerances{speculative_distance(),
                                         settings.linear_slop};
    const float margin = speculative_distance();
    parallel_for(
        active_bodies.size(), 64, [&](std::size_t begin, std::size_t end) {
            for (std::size_t index = begin; index < end; ++index) {
                const ActiveBody& active = active_bodies[index];
                RigidBody& body = *active.body;
                BodyDelta& delta = deltas[active.slot];
                const float travel = length(delta.position);
                if (travel <= fast_travel_fraction *
                                  PhysicsWorldAccess::min_extent(body)) {
                    continue;
                }
                float earliest = 1.0F;
                for (ShapeIndex i = 0; i < body.shape_count(); ++i) {
                    const BoxPose end_pose =
                        world_pose(body.transform(), body.box(i));
                    BoxPose start_pose = end_pose;
                    start_pose.center = end_pose.center - delta.position;
                    const Aabb bounds =
                        grow(merge(box_aabb(start_pose), box_aabb(end_pose)),
                             margin);
                    broad_phase.query_static(bounds, [&](ShapeRef ref) {
                        const BoxShapeCastHit cast =
                            shape_cast_box(start_pose, delta.position,
                                           pose_of(ref), tolerances, earliest);
                        if (cast.hit && !cast.initial_overlap &&
                            cast.fraction < earliest) {
                            earliest = cast.fraction;
                        }
                        return true;
                    });
                }
                if (earliest < 1.0F) {
                    const Vec3 correction = delta.position * (earliest - 1.0F);
                    PhysicsWorldAccess::set_pose(
                        body, body.world_center_of_mass() + correction,
                        body.rotation());
                    delta.position = delta.position * earliest;
                }
            }
        });
}

void PhysicsWorld::Impl::collect_contact_events() {
    VOXEL_PROFILE_ZONE("contact events");
    const std::size_t grain = worth_splitting(awake_count, 512)
                                  ? 512
                                  : std::max<std::size_t>(awake_count, 1);
    const std::size_t blocks = (awake_count + grain - 1) / grain;
    if (event_blocks.size() < blocks) {
        event_blocks.resize(blocks);
    }
    parallel_for(awake_count, grain, [&](std::size_t begin, std::size_t end) {
        EventBlock& block = event_blocks[begin / grain];
        block.events.clear();
        block.impacts.clear();
        for (std::size_t index = begin; index < end; ++index) {
            Contact& contact = contacts[index];
            if (contact.touching != contact.was_touching || contact.touching) {
                const PhysicsContactEvent event =
                    make_contact_event(contact, false);
                block.events.push_back(event);
            }
            contact.was_touching = contact.touching;
            if (!contact.touching) {
                continue;
            }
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
    if (blocks == 1) {
        contact_events.swap(event_blocks[0].events);
        impacts.swap(event_blocks[0].impacts);
    } else {
        impacts.clear();
        contact_events.clear();
        for (std::size_t block = 0; block < blocks; ++block) {
            contact_events.insert(contact_events.end(),
                                  event_blocks[block].events.begin(),
                                  event_blocks[block].events.end());
            impacts.insert(impacts.end(), event_blocks[block].impacts.begin(),
                           event_blocks[block].impacts.end());
        }
    }
    contact_events.insert(contact_events.end(), tail_events.begin(),
                          tail_events.end());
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

    for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
        RigidBody& body = impl.rigid_bodies.at(handle);
        PhysicsWorldAccess::refresh_mass_properties(body);
        if (!body.simulated()) {
            ++stats.inactive_bodies;
        } else if (body.sleeping()) {
            ++stats.sleeping_bodies;
        } else {
            ++stats.awake_bodies;
        }
    }

    impl.awake_hint = stats.awake_bodies;
    impl.sync_sleep_partition();
    impl.timings = StepTimings{};
    {
        SectionTimer timer(impl.timings.broad_phase_ms);
        impl.advance_kinematic_bodies(time);
        impl.update_broad_phase();
    }
    const bool idle = stats.awake_bodies == 0 && !impl.contacts_dirty &&
                      impl.broad_phase.moved_count() == 0 &&
                      !impl.kinematic_moving();
    if (idle) {
        stats.broad_phase_pairs = impl.stats.broad_phase_pairs;
        stats.touching_contacts = impl.stats.touching_contacts;
        stats.contact_points = impl.stats.contact_points;
        stats.islands = impl.stats.islands;
        impl.impacts.clear();
        std::erase_if(impl.contact_events, [](const PhysicsContactEvent& e) {
            return e.phase == ContactPhase::Ended;
        });
        for (PhysicsContactEvent& event : impl.contact_events) {
            event.phase = ContactPhase::Persisted;
        }
        for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
            PhysicsWorldAccess::clear_applied_forces(
                impl.rigid_bodies.at(handle));
        }
        impl.stats = stats;
        ++impl.step_index;
        return;
    }
    {
        SectionTimer timer(impl.timings.pairs_ms);
        impl.update_pairs();
    }
    {
        SectionTimer timer(impl.timings.prune_ms);
        impl.prune_contacts();
        impl.wake_kinematic_contacts();
    }
    {
        SectionTimer timer(impl.timings.collide_ms);
        impl.collide(stats);
    }
    stats.broad_phase_pairs = static_cast<std::uint32_t>(impl.contacts.size());
    stats.touching_contacts = impl.tail_touching;
    stats.contact_points = impl.tail_points;
    for (std::uint32_t index = 0; index < impl.awake_count; ++index) {
        const Contact& contact = impl.contacts[index];
        if (contact.touching) {
            ++stats.touching_contacts;
            stats.contact_points += contact.manifold.point_count;
        }
    }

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

    std::size_t max_index = 0;
    for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
        max_index = std::max<std::size_t>(max_index, handle.index + 1);
    }
    impl.deltas.assign(max_index, BodyDelta{});
    impl.active_bodies.clear();
    for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
        RigidBody& body = impl.rigid_bodies.at(handle);
        if (!body.sleeping() && body.simulated()) {
            impl.active_bodies.push_back({&body, handle.index});
        }
    }
    inputs.rigid_bodies = &impl.rigid_bodies;
    inputs.contacts = std::span<Contact>(impl.contacts).first(impl.awake_count);
    inputs.active_bodies = impl.active_bodies;
    inputs.static_motions = impl.static_motions;
    inputs.deltas = impl.deltas;
    inputs.pool = impl.pool();
    impl.contact_solver.solve(inputs);
    stats.contact_colors = impl.contact_solver.used_colors();
    stats.overflow_contacts = impl.contact_solver.overflow_count();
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
        impl.update_sleep(time, stats);
    }

    for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
        RigidBody& body = impl.rigid_bodies.at(handle);
        PhysicsWorldAccess::clear_applied_forces(body);
    }

    impl.contacts_dirty = false;
    impl.stats = stats;
    ++impl.step_index;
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
