#include "physics/broad_phase.hpp"

namespace voxel {

BroadPhase::ProxyId BroadPhase::create_proxy(ShapeRef ref,
                                             const Aabb& fat_aabb) {
    ProxyId id{};
    if (free_.empty()) {
        proxies_.emplace_back();
        id = static_cast<ProxyId>(proxies_.size() - 1);
    } else {
        id = free_.back();
        free_.pop_back();
    }
    Proxy& proxy = proxies_[static_cast<std::size_t>(id)];
    proxy = Proxy{};
    proxy.ref = ref;
    proxy.fat_aabb = fat_aabb;
    proxy.is_static = ref.is_static();
    proxy.alive = true;
    AabbTree& tree = proxy.is_static ? static_tree_ : dynamic_tree_;
    proxy.node = tree.create_proxy(fat_aabb, static_cast<std::uint32_t>(id));
    buffer_move(id);
    return id;
}

void BroadPhase::destroy_proxy(ProxyId id) {
    Proxy& proxy = proxies_[static_cast<std::size_t>(id)];
    AabbTree& tree = proxy.is_static ? static_tree_ : dynamic_tree_;
    tree.destroy_proxy(proxy.node);
    proxy = Proxy{};
    free_.push_back(id);
}

void BroadPhase::move_proxy(ProxyId id, const Aabb& fat_aabb) {
    Proxy& proxy = proxies_[static_cast<std::size_t>(id)];
    proxy.fat_aabb = fat_aabb;
    AabbTree& tree = proxy.is_static ? static_tree_ : dynamic_tree_;
    tree.move_proxy(proxy.node, fat_aabb);
    buffer_move(id);
}

void BroadPhase::buffer_move(ProxyId id) {
    Proxy& proxy = proxies_[static_cast<std::size_t>(id)];
    if (proxy.moved) {
        return;
    }
    proxy.moved = true;
    move_buffer_.push_back(id);
}

} // namespace voxel
