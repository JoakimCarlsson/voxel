#include "physics/body_access.hpp"
#include "physics/physics_world_impl.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <numeric>
#include <utility>

namespace voxel {

RigidBodyHandle PhysicsWorld::Impl::create_body() {
    const RigidBodyHandle handle = rigid_bodies.emplace();
    if (bodies.size() <= handle.index) {
        bodies.resize(handle.index + 1);
    }
    BodyRecord& record = bodies[handle.index];
    record = BodyRecord{};
    record.handle = handle;
    record.alive = true;
    RigidBody& body = rigid_bodies.at(handle);
    PhysicsWorldAccess::attach_change_log(body, &change_log, handle.index);
    if (body.simulated()) {
        activate_body(handle.index);
    }
    return handle;
}

void PhysicsWorld::Impl::destroy_body(RigidBodyHandle handle) {
    const std::uint32_t slot = handle.index;
    deactivate_body(slot);
    if (slot < rigid_proxies.size()) {
        destroy_proxies(rigid_proxies[slot]);
    }
    PhysicsWorldAccess::detach_change_log(rigid_bodies.at(handle));
    rigid_bodies.erase(handle);
    bodies[slot] = BodyRecord{};
}

void PhysicsWorld::Impl::activate_body(std::uint32_t slot) {
    BodyRecord& record = bodies[slot];
    record.set = awake_set;
    record.local = static_cast<std::uint32_t>(awake_bodies.size());
    awake_bodies.push_back(slot);
    const std::uint32_t island_id = create_island(awake_set);
    Island& island = islands[island_id];
    record.island = island_id;
    record.island_local = 0;
    island.bodies.push_back(slot);
}

void PhysicsWorld::Impl::deactivate_body(std::uint32_t slot) {
    BodyRecord& record = bodies[slot];
    if (record.set != null_link && record.set != awake_set) {
        wake_set(record.set);
    }
    remove_contacts_of(record.handle);
    if (record.set == null_link) {
        return;
    }

    Island& island = islands[record.island];
    const std::uint32_t last_body = island.bodies.back();
    island.bodies[record.island_local] = last_body;
    island.bodies.pop_back();
    if (record.island_local < island.bodies.size()) {
        bodies[last_body].island_local = record.island_local;
    }
    if (island.bodies.empty()) {
        destroy_island(record.island);
    }

    const std::uint32_t last_awake = awake_bodies.back();
    awake_bodies[record.local] = last_awake;
    awake_bodies.pop_back();
    if (record.local < awake_bodies.size()) {
        bodies[last_awake].local = record.local;
    }
    record.set = null_link;
    record.local = null_link;
    record.island = null_link;
    record.island_local = null_link;
}

void PhysicsWorld::Impl::process_body_changes() {
    if (change_log.empty()) {
        return;
    }
    pending_changes.assign(change_log.begin(), change_log.end());
    change_log.clear();
    std::ranges::sort(pending_changes);
    for (const std::uint32_t slot : pending_changes) {
        if (slot >= bodies.size() || !bodies[slot].alive) {
            continue;
        }
        BodyRecord& record = bodies[slot];
        RigidBody& body = rigid_bodies.at(record.handle);
        PhysicsWorldAccess::logged(body) = false;
        PhysicsWorldAccess::refresh_mass_properties(body);
        const bool simulated = body.simulated();
        if (simulated && record.set == null_link) {
            activate_body(slot);
        } else if (!simulated && record.set != null_link) {
            const bool was_sleeping = body.sleeping();
            deactivate_body(slot);
            PhysicsWorldAccess::sleeping(body) = was_sleeping;
        }
        if (simulated) {
            if (!body.sleeping() && record.set != awake_set) {
                wake_set(record.set);
            } else if (body.sleeping() && record.set == awake_set) {
                force_sleep(slot);
            }
        }
        sync_rigid_proxies(record.handle, body);
    }
}

void PhysicsWorld::Impl::prepare_queries() {
    process_body_changes();
    for (const StaticBodyHandle handle : static_bodies.handles()) {
        sync_static_proxies(handle, static_bodies.at(handle));
    }
    refresh_proxy_bounds();
}

std::uint32_t PhysicsWorld::Impl::create_island(std::uint32_t set) {
    std::uint32_t id{};
    if (free_islands.empty()) {
        id = static_cast<std::uint32_t>(islands.size());
        islands.emplace_back();
    } else {
        id = free_islands.back();
        free_islands.pop_back();
    }
    Island& island = islands[id];
    island = Island{};
    island.alive = true;
    island.set = set;
    if (set == awake_set) {
        island.local = static_cast<std::uint32_t>(awake_islands.size());
        awake_islands.push_back(id);
    }
    ++live_islands;
    return id;
}

void PhysicsWorld::Impl::destroy_island(std::uint32_t id) {
    if (split_island_id == id) {
        split_island_id = null_link;
    }
    Island& island = islands[id];
    std::vector<std::uint32_t>& list = island.set == awake_set
                                           ? awake_islands
                                           : sleeping_sets[island.set].islands;
    const std::uint32_t last = list.back();
    list[island.local] = last;
    list.pop_back();
    if (island.local < list.size()) {
        islands[last].local = island.local;
    }
    island = Island{};
    free_islands.push_back(id);
    --live_islands;
}

std::uint32_t PhysicsWorld::Impl::merge_islands(std::uint32_t a,
                                                std::uint32_t b) {
    if (a == b) {
        return a;
    }
    if (a == null_link) {
        return b;
    }
    if (b == null_link) {
        return a;
    }
    std::uint32_t big = a;
    std::uint32_t small = b;
    if (islands[a].bodies.size() < islands[b].bodies.size()) {
        std::swap(big, small);
    }
    Island& big_island = islands[big];
    Island& small_island = islands[small];
    for (const std::uint32_t slot : small_island.bodies) {
        BodyRecord& record = bodies[slot];
        record.island = big;
        record.island_local =
            static_cast<std::uint32_t>(big_island.bodies.size());
        big_island.bodies.push_back(slot);
    }
    for (const ContactLink& link : small_island.contacts) {
        Contact& contact = contacts[link.contact];
        contact.island = big;
        contact.island_local =
            static_cast<std::uint32_t>(big_island.contacts.size());
        big_island.contacts.push_back(link);
    }
    big_island.remove_count += small_island.remove_count;
    destroy_island(small);
    return big;
}

void PhysicsWorld::Impl::split_island(std::uint32_t base_id) {
    std::vector<std::uint32_t> base_bodies = std::move(islands[base_id].bodies);
    std::vector<ContactLink> base_contacts =
        std::move(islands[base_id].contacts);
    islands[base_id].bodies.clear();
    islands[base_id].contacts.clear();
    const auto count = static_cast<std::uint32_t>(base_bodies.size());

    std::vector<std::uint32_t> parents(count);
    std::vector<std::uint32_t> ranks(count, 0U);
    std::iota(parents.begin(), parents.end(), 0U);
    const auto find = [&](std::uint32_t node) {
        while (parents[node] != node) {
            parents[node] = parents[parents[node]];
            node = parents[node];
        }
        return node;
    };
    for (const ContactLink& link : base_contacts) {
        if (link.body_b == null_link) {
            continue;
        }
        std::uint32_t root_a = find(bodies[link.body_a].island_local);
        std::uint32_t root_b = find(bodies[link.body_b].island_local);
        if (root_a == root_b) {
            continue;
        }
        if (ranks[root_a] < ranks[root_b]) {
            std::swap(root_a, root_b);
        }
        parents[root_b] = root_a;
        if (ranks[root_a] == ranks[root_b]) {
            ++ranks[root_a];
        }
    }

    std::uint32_t components = 0;
    for (std::uint32_t i = 0; i < count; ++i) {
        parents[i] = find(i);
        components += parents[i] == i ? 1U : 0U;
    }
    if (components == 1) {
        Island& island = islands[base_id];
        island.bodies = std::move(base_bodies);
        island.contacts = std::move(base_contacts);
        island.remove_count = 0;
        return;
    }

    std::vector<std::uint32_t> root_island(count, null_link);
    std::vector<std::uint32_t> island_ids;
    island_ids.reserve(components);
    for (std::uint32_t i = 0; i < count; ++i) {
        if (parents[i] == i) {
            root_island[i] = static_cast<std::uint32_t>(island_ids.size());
            island_ids.push_back(create_island(awake_set));
        }
    }
    for (std::uint32_t i = 0; i < count; ++i) {
        const std::uint32_t slot = base_bodies[i];
        const std::uint32_t target = island_ids[root_island[parents[i]]];
        Island& island = islands[target];
        BodyRecord& record = bodies[slot];
        record.island = target;
        record.island_local = static_cast<std::uint32_t>(island.bodies.size());
        island.bodies.push_back(slot);
    }
    for (const ContactLink& link : base_contacts) {
        const std::uint32_t target = bodies[link.body_a].island;
        Island& island = islands[target];
        Contact& contact = contacts[link.contact];
        contact.island = target;
        contact.island_local =
            static_cast<std::uint32_t>(island.contacts.size());
        island.contacts.push_back(link);
    }
    destroy_island(base_id);
}

void PhysicsWorld::Impl::split_pending_island() {
    const std::uint32_t id = split_island_id;
    split_island_id = null_link;
    if (id == null_link || id >= islands.size() || !islands[id].alive ||
        islands[id].set != awake_set || islands[id].remove_count == 0) {
        return;
    }
    split_island(id);
}

void PhysicsWorld::Impl::try_sleep_island(std::uint32_t id) {
    if (islands[id].remove_count > 0 && islands[id].bodies.size() > 1) {
        return;
    }
    std::uint32_t set_id{};
    if (free_sets.empty()) {
        set_id = static_cast<std::uint32_t>(sleeping_sets.size());
        sleeping_sets.emplace_back();
    } else {
        set_id = free_sets.back();
        free_sets.pop_back();
    }
    SleepingSet& set = sleeping_sets[set_id];
    set = SleepingSet{};
    set.alive = true;
    Island& island = islands[id];

    for (const std::uint32_t slot : island.bodies) {
        BodyRecord& record = bodies[slot];
        const std::uint32_t last = awake_bodies.back();
        awake_bodies[record.local] = last;
        awake_bodies.pop_back();
        if (record.local < awake_bodies.size()) {
            bodies[last].local = record.local;
        }
        RigidBody& body = rigid_bodies.at(record.handle);
        PhysicsWorldAccess::sleeping(body) = true;
        PhysicsWorldAccess::linear_velocity(body) = Vec3{};
        PhysicsWorldAccess::angular_velocity(body) = Vec3{};
        PhysicsWorldAccess::sleep_velocity(body) = 0.0F;
        record.set = set_id;
        record.local = static_cast<std::uint32_t>(set.bodies.size());
        set.bodies.push_back(slot);

        for (const std::uint32_t key : record.edges) {
            const std::uint32_t contact_id = key >> 1U;
            const Contact& contact = contacts[contact_id];
            if (contact.color != null_link) {
                continue;
            }
            const std::uint32_t side = key & 1U;
            std::uint32_t other = null_link;
            if (side == 1U) {
                other = bodies[contact.shape_a.rigid.index].set;
            } else if (!contact.shape_b.is_static()) {
                other = bodies[contact.shape_b.rigid.index].set;
            }
            if (other == awake_set) {
                continue;
            }
            list_remove(awake_contacts, contact_id);
            disabled_add(contact_id);
        }
    }

    for (const ContactLink& link : island.contacts) {
        Contact& contact = contacts[link.contact];
        graph_remove(link.contact);
        mark_awake(link.contact, false);
        contact.set = set_id;
        contact.local = static_cast<std::uint32_t>(set.contacts.size());
        set.contacts.push_back(link.contact);
        set.events.push_back(make_contact_event(contact, true));
        ++sleeping_touching;
        sleeping_points += contact.manifold.point_count;
    }

    {
        Island& moved = islands[id];
        const std::uint32_t last = awake_islands.back();
        awake_islands[moved.local] = last;
        awake_islands.pop_back();
        if (moved.local < awake_islands.size()) {
            islands[last].local = moved.local;
        }
        moved.set = set_id;
        moved.local = static_cast<std::uint32_t>(set.islands.size());
        set.islands.push_back(id);
    }
    sleeping_body_count += static_cast<std::uint32_t>(set.bodies.size());
    if (split_island_id == id) {
        split_island_id = null_link;
    }
}

void PhysicsWorld::Impl::wake_set(std::uint32_t set_id) {
    SleepingSet& set = sleeping_sets[set_id];
    for (const std::uint32_t slot : set.bodies) {
        BodyRecord& record = bodies[slot];
        record.set = awake_set;
        record.local = static_cast<std::uint32_t>(awake_bodies.size());
        awake_bodies.push_back(slot);
        RigidBody& body = rigid_bodies.at(record.handle);
        PhysicsWorldAccess::sleeping(body) = false;
        PhysicsWorldAccess::sleep_time(body) = 0.0F;
        for (const std::uint32_t key : record.edges) {
            const std::uint32_t contact_id = key >> 1U;
            if (contacts[contact_id].set == disabled_set) {
                list_remove(disabled_contacts, contact_id);
                awake_add(contact_id);
            }
        }
    }
    for (const std::uint32_t contact_id : set.contacts) {
        Contact& contact = contacts[contact_id];
        --sleeping_touching;
        sleeping_points -= contact.manifold.point_count;
        graph_add(contact_id);
    }
    for (const std::uint32_t island_id : set.islands) {
        Island& island = islands[island_id];
        island.set = awake_set;
        island.local = static_cast<std::uint32_t>(awake_islands.size());
        awake_islands.push_back(island_id);
    }
    sleeping_body_count -= static_cast<std::uint32_t>(set.bodies.size());
    set = SleepingSet{};
    free_sets.push_back(set_id);
}

void PhysicsWorld::Impl::force_sleep(std::uint32_t slot) {
    std::uint32_t island_id = bodies[slot].island;
    if (islands[island_id].remove_count > 0 &&
        islands[island_id].bodies.size() > 1) {
        split_island(island_id);
        island_id = bodies[slot].island;
    }
    try_sleep_island(island_id);
}

void PhysicsWorld::Impl::finalize_sleep(StepTime time, PhysicsStats& stats) {
    if (island_awake.size() < islands.size()) {
        island_awake.resize(islands.size(), 0U);
    }
    for (const std::uint32_t id : awake_islands) {
        island_awake[id] = 0U;
    }
    std::uint32_t candidate = null_link;
    float candidate_time = 0.0F;
    for (std::uint32_t index = 0; index < awake_bodies.size(); ++index) {
        const std::uint32_t slot = awake_bodies[index];
        const BodyRecord& record = bodies[slot];
        RigidBody& body = rigid_bodies.at(record.handle);
        const Vec3 extent = PhysicsWorldAccess::max_extent(body);
        const float reach = length(extent);
        const float velocity = length(body.linear_velocity()) +
                               length(body.angular_velocity()) * reach;
        const BodyDelta& delta = deltas[index];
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
        const Island& island = islands[record.island];
        PhysicsWorldAccess::island(body) = island.bodies.front();
        if (sleep_time <= settings.time_to_sleep) {
            island_awake[record.island] = 1U;
        } else if (island.remove_count > 0 && (sleep_time > candidate_time ||
                                               (sleep_time == candidate_time &&
                                                record.island > candidate))) {
            candidate = record.island;
            candidate_time = sleep_time;
        }
    }

    if (settings.sleeping_enabled) {
        split_island_id = candidate;
        for (std::size_t i = awake_islands.size(); i > 0; --i) {
            const std::uint32_t id = awake_islands[i - 1];
            if (island_awake[id] == 0U) {
                try_sleep_island(id);
            }
        }
    } else {
        split_island_id = null_link;
    }
    stats.islands = live_islands;
}

#ifndef NDEBUG

namespace {

/**
 * @brief Aborts the process with a diagnostic when a validation condition
 * fails.
 * @param condition Condition that must hold.
 * @param what Text of the condition.
 * @param line Source line of the check.
 */
void require(bool condition, const char* what, int line) {
    if (!condition) {
        std::fprintf(stderr, "physics validation failed at line %d: %s\n", line,
                     what);
        std::abort();
    }
}

} // namespace

#define VOXEL_REQUIRE(condition) require((condition), #condition, __LINE__)

void PhysicsWorld::Impl::validate() const {
    std::uint32_t awake_seen = 0;
    std::uint32_t sleeping_seen = 0;
    for (std::uint32_t slot = 0; slot < bodies.size(); ++slot) {
        const BodyRecord& record = bodies[slot];
        if (!record.alive) {
            continue;
        }
        const RigidBody& body = rigid_bodies.at(record.handle);
        if (record.set == null_link) {
            VOXEL_REQUIRE(!body.simulated());
            continue;
        }
        VOXEL_REQUIRE(body.simulated());
        VOXEL_REQUIRE(record.island != null_link);
        const Island& island = islands[record.island];
        VOXEL_REQUIRE(island.alive);
        VOXEL_REQUIRE(island.set == record.set);
        VOXEL_REQUIRE(record.island_local < island.bodies.size());
        VOXEL_REQUIRE(island.bodies[record.island_local] == slot);
        if (record.set == awake_set) {
            ++awake_seen;
            VOXEL_REQUIRE(awake_bodies[record.local] == slot);
        } else {
            ++sleeping_seen;
            VOXEL_REQUIRE(sleeping_sets[record.set].alive);
            VOXEL_REQUIRE(sleeping_sets[record.set].bodies[record.local] ==
                          slot);
        }
    }
    VOXEL_REQUIRE(awake_seen == awake_bodies.size());
    VOXEL_REQUIRE(sleeping_seen == sleeping_body_count);

    std::uint32_t live_seen = 0;
    for (std::uint32_t id = 0; id < islands.size(); ++id) {
        const Island& island = islands[id];
        if (!island.alive) {
            continue;
        }
        ++live_seen;
        VOXEL_REQUIRE(!island.bodies.empty());
        const std::vector<std::uint32_t>& list =
            island.set == awake_set ? awake_islands
                                    : sleeping_sets[island.set].islands;
        VOXEL_REQUIRE(island.local < list.size());
        VOXEL_REQUIRE(list[island.local] == id);
        for (std::uint32_t i = 0; i < island.contacts.size(); ++i) {
            const Contact& contact = contacts[island.contacts[i].contact];
            VOXEL_REQUIRE(contact.alive);
            VOXEL_REQUIRE(contact.island == id);
            VOXEL_REQUIRE(contact.island_local == i);
            VOXEL_REQUIRE(contact.linked);
        }
    }
    VOXEL_REQUIRE(live_seen == live_islands);

    std::size_t graph_seen = 0;
    std::size_t sleeping_touching_seen = 0;
    std::size_t live_contacts = 0;
    for (std::uint32_t id = 0; id < contacts.size(); ++id) {
        const Contact& contact = contacts[id];
        if (!contact.alive) {
            continue;
        }
        ++live_contacts;
        VOXEL_REQUIRE(contact_index.contains(
            pair_key({contact.shape_a, contact.shape_b})));
        const BodyRecord& a = bodies[contact.shape_a.rigid.index];
        const std::uint32_t set_b =
            contact.shape_b.is_static()
                ? null_link
                : bodies[contact.shape_b.rigid.index].set;
        for (std::uint32_t side = 0; side < 2; ++side) {
            const ShapeRef ref = side == 0 ? contact.shape_a : contact.shape_b;
            const std::vector<std::uint32_t>& edges =
                ref.is_static() ? static_edges[ref.fixed.index]
                                : bodies[ref.rigid.index].edges;
            VOXEL_REQUIRE(contact.edge_local[side] < edges.size());
            VOXEL_REQUIRE(edges[contact.edge_local[side]] ==
                          ((id << 1U) | side));
        }
        if (contact.color != null_link) {
            ++graph_seen;
            VOXEL_REQUIRE(contact.set == awake_set);
            VOXEL_REQUIRE(contact.linked);
            VOXEL_REQUIRE(contact.touching);
            VOXEL_REQUIRE(graph.contacts(contact.color)[contact.local] == id);
            VOXEL_REQUIRE(a.set == awake_set);
            VOXEL_REQUIRE(contact.shape_b.is_static() || set_b == awake_set);
        } else if (contact.set == awake_set) {
            VOXEL_REQUIRE(!contact.linked);
            VOXEL_REQUIRE(awake_contacts[contact.local] == id);
            VOXEL_REQUIRE(a.set == awake_set || set_b == awake_set);
        } else if (contact.set == disabled_set) {
            VOXEL_REQUIRE(!contact.linked);
            VOXEL_REQUIRE(disabled_contacts[contact.local] == id);
            VOXEL_REQUIRE(a.set != awake_set);
            VOXEL_REQUIRE(set_b != awake_set);
        } else {
            VOXEL_REQUIRE(contact.set != null_link);
            VOXEL_REQUIRE(contact.linked);
            VOXEL_REQUIRE(contact.touching);
            ++sleeping_touching_seen;
            VOXEL_REQUIRE(sleeping_sets[contact.set].contacts[contact.local] ==
                          id);
            VOXEL_REQUIRE(a.set == contact.set);
            VOXEL_REQUIRE(contact.shape_b.is_static() || set_b == contact.set);
        }
    }
    VOXEL_REQUIRE(graph_seen == graph.size());
    VOXEL_REQUIRE(sleeping_touching_seen == sleeping_touching);
    VOXEL_REQUIRE(live_contacts == contacts.size() - free_contacts.size());
}

#undef VOXEL_REQUIRE

#endif

} // namespace voxel
