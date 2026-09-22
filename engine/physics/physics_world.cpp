#include "core/profiling.hpp"
#include "physics/body_access.hpp"
#include "physics/contact_recycle.hpp"
#include "physics/physics_world_impl.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <limits>
#include <numbers>
#include <span>
#include <vector>
#include <voxel/physics_world.hpp>

namespace voxel {

namespace {

constexpr float max_rotation_per_step = 0.25F * std::numbers::pi_v<float>;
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

[[nodiscard]] float shape_margin(const BoxShape& shape) noexcept {
    const float extent = std::max(
        {shape.half_extents.x, shape.half_extents.y, shape.half_extents.z});
    return std::min(max_aabb_margin, aabb_margin_fraction * 2.0F * extent);
}

} // namespace

void PhysicsWorld::Impl::integrate_velocities(RigidBody& body,
                                              float h) const noexcept {
    Vec3& v = PhysicsWorldAccess::linear_velocity(body);
    Vec3& w = PhysicsWorldAccess::angular_velocity(body);
    const Vec3 force = PhysicsWorldAccess::applied_force(body) +
                       body.constant_force() +
                       settings.gravity * (body.gravity_scale() * body.mass());
    const Vec3 torque =
        PhysicsWorldAccess::applied_torque(body) + body.constant_torque();
    const float linear_damp = 1.0F / (1.0F + h * body.linear_damp());
    const float angular_damp = 1.0F / (1.0F + h * body.angular_damp());
    v = (v + force * (body.inverse_mass() * h)) * linear_damp;
    w = (w + body.inverse_inertia_world() * torque * h) * angular_damp;
}

void PhysicsWorld::Impl::integrate_positions(RigidBody& body,
                                             StepTime time) const noexcept {
    const float h = time.h;
    Vec3& w = PhysicsWorldAccess::angular_velocity(body);
    const float max_angular_speed = max_rotation_per_step * time.inv_dt;
    const float angular_speed = length(w);
    if (angular_speed > max_angular_speed) {
        w = w * (max_angular_speed / angular_speed);
    }
    const Vec3 center =
        body.world_center_of_mass() + body.linear_velocity() * h;
    const Quat rotation = integrate_rotation(body.rotation(), w * h);
    PhysicsWorldAccess::set_pose(body, center, rotation);
}

ContactBodies PhysicsWorld::Impl::bodies_of(Contact& contact) noexcept {
    ContactBodies bodies{};
    bodies.a = rigid_bodies.find(contact.shape_a.rigid);
    bodies.delta_a = &deltas[contact.shape_a.rigid.index];
    if (!contact.shape_b.is_static()) {
        bodies.b = rigid_bodies.find(contact.shape_b.rigid);
        bodies.delta_b = &deltas[contact.shape_b.rigid.index];
    } else if (contact.shape_b.fixed.index < static_motions.size()) {
        bodies.motion_b = &static_motions[contact.shape_b.fixed.index];
    }
    return bodies;
}

void PhysicsWorld::Impl::prepare_contacts(const SolverContext& context) {
    VOXEL_PROFILE_ZONE("prepare contacts");
    active_contacts.clear();
    dynamic_contacts.clear();
    static_contacts.clear();
    for (Contact& contact : contacts) {
        if (contact.solve) {
            auto& indices = contact.shape_b.is_static() ? static_contacts
                                                        : dynamic_contacts;
            indices.push_back(active_contacts.size());
            active_contacts.push_back({&contact, bodies_of(contact)});
            prepare_contact(contact, active_contacts.back().bodies, context);
        }
    }
}

void PhysicsWorld::Impl::warm_start(std::uint32_t substep) noexcept {
    VOXEL_PROFILE_ZONE("warm start contacts");
    static_cast<void>(substep);
    for (const ActiveContact& active : active_contacts) {
        warm_start_contact(*active.contact, active.bodies);
    }
}

void PhysicsWorld::Impl::solve_contacts(const SolverContext& context,
                                        bool use_bias) noexcept {
    VOXEL_PROFILE_ZONE("solve contacts");
    for (const std::size_t index : dynamic_contacts) {
        const ActiveContact& active = active_contacts[index];
        solve_contact(*active.contact, active.bodies, context, use_bias);
    }
    for (const std::size_t index : static_contacts) {
        const ActiveContact& active = active_contacts[index];
        solve_contact(*active.contact, active.bodies, context, use_bias);
    }
}

void PhysicsWorld::Impl::apply_restitution(
    const SolverContext& context) noexcept {
    for (const ActiveContact& active : active_contacts) {
        voxel::apply_restitution(*active.contact, active.bodies, context);
    }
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

void PhysicsWorld::Impl::remove_contact(std::uint32_t index) {
    const Contact& contact = contacts[index];
    contact_index.erase(pair_key({contact.shape_a, contact.shape_b}));
    const std::uint32_t last = static_cast<std::uint32_t>(contacts.size() - 1);
    if (index != last) {
        contacts[index] = contacts[last];
        contact_index[pair_key(
            {contacts[index].shape_a, contacts[index].shape_b})] = index;
    }
    contacts.pop_back();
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
        entry.proxies.push_back(
            broad_phase.create_proxy(ShapeRef{{}, handle, i}, fat));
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

void PhysicsWorld::Impl::wake_kinematic_contacts() noexcept {
    for (const Contact& contact : contacts) {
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
    const float speculative = speculative_distance();
    for (const RigidBodyHandle handle : rigid_bodies.handles()) {
        RigidBody& body = rigid_bodies.at(handle);
        sync_rigid_proxies(handle, body);
        if (body.sleeping() || !body.simulated()) {
            continue;
        }
        BodyProxies& entry = rigid_proxies[handle.index];
        for (ShapeIndex i = 0; i < entry.proxies.size(); ++i) {
            const BoxShape& shape = body.box(i);
            const Aabb tight = grow(
                box_aabb(world_pose(body.transform(), shape)), speculative);
            const BroadPhase::ProxyId proxy = entry.proxies[i];
            if (!contains(broad_phase.fat_aabb(proxy), tight)) {
                broad_phase.move_proxy(proxy, grow(tight, shape_margin(shape)));
            }
        }
    }
}

void PhysicsWorld::Impl::update_pairs() {
    broad_phase.update_pairs([this](BroadPhase::ProxyId a,
                                    BroadPhase::ProxyId b) {
        const ShapeRef ref_a = broad_phase.shape(a);
        const ShapeRef ref_b = broad_phase.shape(b);
        const std::uint64_t key = pair_key({ref_a, ref_b});
        if (contact_index.contains(key)) {
            return;
        }
        Contact contact{};
        contact.shape_a = ref_a;
        contact.shape_b = ref_b;
        contact.proxy_a = a;
        contact.proxy_b = b;
        contact_index.emplace(key, static_cast<std::uint32_t>(contacts.size()));
        contacts.push_back(contact);
    });
}

void PhysicsWorld::Impl::prune_contacts() {
    for (std::uint32_t i = 0; i < contacts.size();) {
        const Contact& contact = contacts[i];
        if (!overlaps(broad_phase.fat_aabb(contact.proxy_a),
                      broad_phase.fat_aabb(contact.proxy_b))) {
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
    for (Contact& contact : contacts) {
        const RigidBody& body_a = rigid_bodies.at(contact.shape_a.rigid);
        const bool b_static = contact.shape_b.is_static();
        const bool b_sleeping =
            !b_static && rigid_bodies.at(contact.shape_b.rigid).sleeping();
        if (body_a.sleeping() && (b_static || b_sleeping)) {
            contact.solve = false;
            continue;
        }
        const ContactPoses poses{pose_of(contact.shape_a),
                                 pose_of(contact.shape_b)};
        if (settings.contact_recycling_enabled &&
            try_recycle_contact(contact, poses, tolerances)) {
            ++stats.recycled_contacts;
        } else {
            collide_boxes(poses.a, poses.b, tolerances, contact.manifold);
            cache_contact(contact, poses);
        }
        contact.touching = contact.manifold.point_count > 0;
        contact.solve = contact.touching;
        if (contact.touching && !b_static) {
            RigidBody& body_b = rigid_bodies.at(contact.shape_b.rigid);
            if (body_a.sleeping() != body_b.sleeping()) {
                body_b.set_sleeping(false);
                rigid_bodies.at(contact.shape_a.rigid).set_sleeping(false);
            }
        }
        const PhysicsMaterial& material_a = shape_of(contact.shape_a).material;
        const PhysicsMaterial& material_b = shape_of(contact.shape_b).material;
        contact.friction = std::sqrt(material_a.friction * material_b.friction);
        contact.restitution =
            std::max(material_a.restitution, material_b.restitution);
        contact.rolling_resistance = std::max(material_a.rolling_resistance,
                                              material_b.rolling_resistance);
    }
}

void PhysicsWorld::Impl::update_sleep(StepTime time, PhysicsStats& stats) {
    VOXEL_PROFILE_ZONE("islands and sleep");
    islands.reset(deltas.size());
    for (const Contact& contact : contacts) {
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

    std::vector<bool> counted(deltas.size(), false);
    for (const RigidBodyHandle handle : rigid_bodies.handles()) {
        RigidBody& body = rigid_bodies.at(handle);
        if (!body.simulated()) {
            continue;
        }
        const std::uint32_t island = islands.root(handle.index);
        if (!counted[island]) {
            counted[island] = true;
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

    impl.advance_kinematic_bodies(time);
    impl.update_broad_phase();
    impl.update_pairs();
    impl.prune_contacts();
    impl.wake_kinematic_contacts();
    impl.collide(stats);
    stats.broad_phase_pairs = static_cast<std::uint32_t>(impl.contacts.size());
    for (const Contact& contact : impl.contacts) {
        if (contact.touching) {
            ++stats.touching_contacts;
            stats.contact_points += contact.manifold.point_count;
        }
    }

    SolverContext context{};
    context.h = time.h;
    context.inv_h = 1.0F / time.h;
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
            impl.active_bodies.push_back({&body, &impl.deltas[handle.index]});
        }
    }
    impl.prepare_contacts(context);

    for (std::uint32_t substep = 0; substep < settings.substeps; ++substep) {
        for (const ActiveBody& active : impl.active_bodies) {
            impl.integrate_velocities(*active.body, time.h);
        }
        impl.warm_start(substep);
        impl.solve_contacts(context, true);
        for (const ActiveBody& active : impl.active_bodies) {
            RigidBody& body = *active.body;
            impl.integrate_positions(body, time);
            BodyDelta& delta = *active.delta;
            delta.position = delta.position + body.linear_velocity() * time.h;
            delta.rotation = integrate_rotation(
                delta.rotation, body.angular_velocity() * time.h);
        }
        impl.solve_contacts(context, false);
    }
    impl.apply_restitution(context);
    impl.impacts.clear();
    impl.contact_events.clear();
    for (Contact& contact : impl.contacts) {
        if (contact.touching != contact.was_touching || contact.touching) {
            PhysicsContactEvent event{};
            event.phase = !contact.touching      ? ContactPhase::Ended
                          : contact.was_touching ? ContactPhase::Persisted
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
            impl.contact_events.push_back(event);
        }
        contact.was_touching = contact.touching;
        if (!contact.touching) {
            continue;
        }
        for (std::uint32_t i = 0; i < contact.manifold.point_count; ++i) {
            const ManifoldPoint& point = contact.manifold.points[i];
            if (point.peak_normal_impulse > 0.0F) {
                impl.impacts.push_back(
                    ImpactSample{contact.shape_a, contact.shape_b, point.point,
                                 contact.manifold.normal,
                                 std::max(-point.relative_velocity, 0.0F),
                                 point.peak_normal_impulse});
            }
        }
    }
    impl.update_sleep(time, stats);

    for (const RigidBodyHandle handle : impl.rigid_bodies.handles()) {
        RigidBody& body = impl.rigid_bodies.at(handle);
        PhysicsWorldAccess::clear_applied_forces(body);
    }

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
