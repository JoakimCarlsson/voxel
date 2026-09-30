#include "physics/body_access.hpp"
#include "physics/physics_world_impl.hpp"

#include <algorithm>

namespace voxel {

std::vector<std::uint32_t>& PhysicsWorld::Impl::edges_of(ShapeRef ref) {
    if (ref.is_static()) {
        if (static_edges.size() <= ref.fixed.index) {
            static_edges.resize(ref.fixed.index + 1);
        }
        return static_edges[ref.fixed.index];
    }
    return bodies[ref.rigid.index].edges;
}

void PhysicsWorld::Impl::add_edge(std::uint32_t id, EdgeSide side) {
    Contact& contact = contacts[id];
    const auto index = static_cast<std::uint32_t>(side);
    std::vector<std::uint32_t>& list =
        edges_of(index == 0 ? contact.shape_a : contact.shape_b);
    contact.edge_local[index] = static_cast<std::uint32_t>(list.size());
    list.push_back((id << 1U) | index);
}

void PhysicsWorld::Impl::remove_edge(std::uint32_t id, EdgeSide side) {
    Contact& contact = contacts[id];
    const auto index = static_cast<std::uint32_t>(side);
    std::vector<std::uint32_t>& list =
        edges_of(index == 0 ? contact.shape_a : contact.shape_b);
    const std::uint32_t local = contact.edge_local[index];
    const std::uint32_t last = list.back();
    list[local] = last;
    list.pop_back();
    if (local < list.size()) {
        contacts[last >> 1U].edge_local[last & 1U] = local;
    }
    contact.edge_local[index] = null_link;
}

void PhysicsWorld::Impl::list_remove(std::vector<std::uint32_t>& list,
                                     std::uint32_t id) {
    const std::uint32_t local = contacts[id].local;
    const std::uint32_t last = list.back();
    list[local] = last;
    list.pop_back();
    if (local < list.size()) {
        contacts[last].local = local;
    }
    contacts[id].local = null_link;
}

void PhysicsWorld::Impl::mark_awake(std::uint32_t id, bool awake) {
    const std::size_t word = id / 64U;
    if (awake_bits.size() <= word) {
        awake_bits.resize(word + 1, 0U);
    }
    const std::uint64_t bit = std::uint64_t{1} << (id % 64U);
    if (awake) {
        awake_bits[word] |= bit;
    } else {
        awake_bits[word] &= ~bit;
    }
}

void PhysicsWorld::Impl::awake_add(std::uint32_t id) {
    mark_awake(id, true);
    Contact& contact = contacts[id];
    contact.set = awake_set;
    contact.color = null_link;
    contact.local = static_cast<std::uint32_t>(awake_contacts.size());
    awake_contacts.push_back(id);
}

void PhysicsWorld::Impl::disabled_add(std::uint32_t id) {
    mark_awake(id, false);
    Contact& contact = contacts[id];
    contact.set = disabled_set;
    contact.color = null_link;
    contact.local = static_cast<std::uint32_t>(disabled_contacts.size());
    disabled_contacts.push_back(id);
}

void PhysicsWorld::Impl::graph_add(std::uint32_t id) {
    Contact& contact = contacts[id];
    graph.reserve_bodies(bodies.size());
    const bool b_static = contact.shape_b.is_static();
    const GraphSlot slot = graph.add(
        id, GraphBodies{contact.shape_a.rigid.index,
                        b_static ? 0U : contact.shape_b.rigid.index, b_static});
    contact.color = slot.color;
    contact.local = slot.local;
    contact.set = awake_set;
    mark_awake(id, true);
}

void PhysicsWorld::Impl::graph_remove(std::uint32_t id) {
    Contact& contact = contacts[id];
    const bool b_static = contact.shape_b.is_static();
    const std::uint32_t moved = graph.remove(
        GraphSlot{contact.color, contact.local},
        GraphBodies{contact.shape_a.rigid.index,
                    b_static ? 0U : contact.shape_b.rigid.index, b_static});
    if (moved != null_link) {
        contacts[moved].local = contact.local;
    }
    contact.color = null_link;
    contact.local = null_link;
}

std::uint32_t PhysicsWorld::Impl::create_contact(const ProxyPair& pair) {
    std::uint32_t id{};
    if (free_contacts.empty()) {
        id = static_cast<std::uint32_t>(contacts.size());
        contacts.emplace_back();
    } else {
        id = free_contacts.back();
        free_contacts.pop_back();
    }
    Contact& contact = contacts[id];
    contact = Contact{};
    contact.alive = true;
    contact.shape_a = broad_phase.shape(pair.a);
    contact.shape_b = broad_phase.shape(pair.b);
    contact.proxy_a = pair.a;
    contact.proxy_b = pair.b;
    contact_index.emplace(pair.key, id);
    add_edge(id, EdgeSide::A);
    add_edge(id, EdgeSide::B);

    const bool a_awake = bodies[contact.shape_a.rigid.index].set == awake_set;
    const bool b_awake = !contact.shape_b.is_static() &&
                         bodies[contact.shape_b.rigid.index].set == awake_set;
    if (a_awake || b_awake) {
        awake_add(id);
    } else {
        disabled_add(id);
    }
    return id;
}

void PhysicsWorld::Impl::destroy_contact(std::uint32_t id, bool wake) {
    Contact& contact = contacts[id];
    contact_index.erase(pair_key({contact.shape_a, contact.shape_b}));
    const std::uint32_t slot_a = contact.shape_a.rigid.index;
    const std::uint32_t slot_b =
        contact.shape_b.is_static() ? null_link : contact.shape_b.rigid.index;

    if (wake && contact.linked) {
        if (bodies[slot_a].set != awake_set &&
            bodies[slot_a].set != null_link) {
            wake_set(bodies[slot_a].set);
        }
        if (slot_b != null_link && bodies[slot_b].set != awake_set &&
            bodies[slot_b].set != null_link) {
            wake_set(bodies[slot_b].set);
        }
    }

    remove_edge(id, EdgeSide::A);
    remove_edge(id, EdgeSide::B);

    if (contact.island != null_link) {
        unlink_contact(id);
    }
    if (contact.color != null_link) {
        graph_remove(id);
    } else if (contact.set == awake_set) {
        list_remove(awake_contacts, id);
    } else if (contact.set == disabled_set) {
        list_remove(disabled_contacts, id);
    } else if (contact.set != null_link) {
        SleepingSet& set = sleeping_sets[contact.set];
        list_remove(set.contacts, id);
        if (contact.touching) {
            --sleeping_touching;
            sleeping_points -= contact.manifold.point_count;
        }
    }
    mark_awake(id, false);
    contact.alive = false;
    contact.set = null_link;
    free_contacts.push_back(id);
}

void PhysicsWorld::Impl::remove_contacts_of(RigidBodyHandle handle) {
    if (handle.index >= bodies.size()) {
        return;
    }
    while (!bodies[handle.index].edges.empty()) {
        destroy_contact(bodies[handle.index].edges.back() >> 1U, true);
    }
}

void PhysicsWorld::Impl::remove_contacts_of(StaticBodyHandle handle) {
    if (handle.index >= static_edges.size()) {
        return;
    }
    while (!static_edges[handle.index].empty()) {
        destroy_contact(static_edges[handle.index].back() >> 1U, true);
    }
}

void PhysicsWorld::Impl::link_contact(std::uint32_t id) {
    Contact& contact = contacts[id];
    const std::uint32_t slot_a = contact.shape_a.rigid.index;
    const bool b_static = contact.shape_b.is_static();
    const std::uint32_t slot_b =
        b_static ? null_link : contact.shape_b.rigid.index;

    if (slot_b != null_link) {
        const std::uint32_t set_a = bodies[slot_a].set;
        const std::uint32_t set_b = bodies[slot_b].set;
        if (set_a == awake_set && set_b != awake_set && set_b != null_link) {
            wake_set(set_b);
        } else if (set_b == awake_set && set_a != awake_set &&
                   set_a != null_link) {
            wake_set(set_a);
        }
    }

    const std::uint32_t island_a = bodies[slot_a].island;
    const std::uint32_t island_b =
        slot_b == null_link ? null_link : bodies[slot_b].island;
    const std::uint32_t merged = merge_islands(island_a, island_b);

    Island& island = islands[merged];
    contact.island = merged;
    contact.island_local = static_cast<std::uint32_t>(island.contacts.size());
    island.contacts.push_back({id, slot_a, slot_b});
    contact.linked = true;
}

void PhysicsWorld::Impl::unlink_contact(std::uint32_t id) {
    Contact& contact = contacts[id];
    Island& island = islands[contact.island];
    const std::uint32_t local = contact.island_local;
    const ContactLink last = island.contacts.back();
    island.contacts[local] = last;
    island.contacts.pop_back();
    if (local < island.contacts.size()) {
        contacts[last.contact].island_local = local;
    }
    ++island.remove_count;
    contact.island = null_link;
    contact.island_local = null_link;
    contact.linked = false;
}

} // namespace voxel
