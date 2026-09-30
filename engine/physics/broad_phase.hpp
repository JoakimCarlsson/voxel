#pragma once

#include "physics/aabb_tree.hpp"

#include <cstdint>
#include <vector>
#include <voxel/box_shape.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct ShapeRef {
    RigidBodyHandle rigid{};
    StaticBodyHandle fixed{};
    ShapeIndex shape{};

    [[nodiscard]] constexpr bool is_static() const noexcept {
        return fixed.valid();
    }
    [[nodiscard]] constexpr bool
    operator==(const ShapeRef&) const noexcept = default;
};

[[nodiscard]] constexpr std::uint32_t pack_shape_ref(ShapeRef ref) noexcept {
    const std::uint32_t body =
        ref.is_static() ? ref.fixed.index : ref.rigid.index;
    return (ref.is_static() ? 0x80000000U : 0U) | ((body & 0x7FFFFU) << 12) |
           (ref.shape & 0xFFFU);
}

struct ShapePair {
    ShapeRef a{};
    ShapeRef b{};
};

[[nodiscard]] constexpr std::uint64_t pair_key(ShapePair pair) noexcept {
    const std::uint32_t pa = pack_shape_ref(pair.a);
    const std::uint32_t pb = pack_shape_ref(pair.b);
    const std::uint32_t lo = pa < pb ? pa : pb;
    const std::uint32_t hi = pa < pb ? pb : pa;
    return (static_cast<std::uint64_t>(lo) << 32) | hi;
}

class BroadPhase final {
  public:
    using ProxyId = std::int32_t;
    static constexpr ProxyId null_proxy = -1;

    [[nodiscard]] ProxyId create_proxy(ShapeRef ref, const Aabb& fat_aabb,
                                       bool kinematic = false);
    void destroy_proxy(ProxyId id);
    void move_proxy(ProxyId id, const Aabb& fat_aabb);

    [[nodiscard]] const Aabb& fat_aabb(ProxyId id) const noexcept {
        return proxies_[static_cast<std::size_t>(id)].fat_aabb;
    }
    [[nodiscard]] const ShapeRef& shape(ProxyId id) const noexcept {
        return proxies_[static_cast<std::size_t>(id)].ref;
    }
    [[nodiscard]] std::size_t proxy_count() const noexcept {
        return static_tree_.proxy_count() + kinematic_tree_.proxy_count() +
               dynamic_tree_.proxy_count();
    }

    [[nodiscard]] std::size_t moved_count() const noexcept {
        return move_buffer_.size();
    }

    template <class Callback>
    void query_moved(std::size_t begin, std::size_t end,
                     Callback&& on_pair) const {
        for (std::size_t slot = begin; slot < end; ++slot) {
            const ProxyId query_id = move_buffer_[slot];
            const Proxy& query = proxies_[static_cast<std::size_t>(query_id)];
            if (!query.alive) {
                continue;
            }
            const AabbTree* found_tree = &dynamic_tree_;
            const auto visit = [&](AabbTree::NodeId node) {
                const ProxyId found_id =
                    static_cast<ProxyId>(found_tree->user_data(node));
                if (found_id == query_id) {
                    return true;
                }
                const Proxy& found =
                    proxies_[static_cast<std::size_t>(found_id)];
                if (!query.is_static && !found.is_static &&
                    query.ref.rigid == found.ref.rigid) {
                    return true;
                }
                if (found.moved && found_id < query_id) {
                    return true;
                }
                const bool query_first =
                    !query.is_static &&
                    (found.is_static || query_id < found_id);
                if (query_first) {
                    on_pair(query_id, found_id);
                } else {
                    on_pair(found_id, query_id);
                }
                return true;
            };
            dynamic_tree_.query(query.fat_aabb, visit);
            if (!query.is_static) {
                found_tree = &static_tree_;
                static_tree_.query(query.fat_aabb, visit);
                found_tree = &kinematic_tree_;
                kinematic_tree_.query(query.fat_aabb, visit);
            }
        }
    }

    template <class Callback> void update_pairs(Callback&& on_pair) {
        query_moved(0, move_buffer_.size(), on_pair);
        clear_moves();
    }

    void clear_moves() {
        for (const ProxyId id : move_buffer_) {
            proxies_[static_cast<std::size_t>(id)].moved = false;
        }
        move_buffer_.clear();
    }

    template <class Callback>
    void query(const Aabb& aabb, Callback&& callback) const {
        bool wants_more = true;
        const auto visit = [&](const AabbTree& tree) {
            tree.query(aabb, [&](AabbTree::NodeId node) {
                const ProxyId proxy =
                    static_cast<ProxyId>(tree.user_data(node));
                wants_more = callback(shape(proxy));
                return wants_more;
            });
        };
        visit(static_tree_);
        if (wants_more) {
            visit(kinematic_tree_);
        }
        if (wants_more) {
            visit(dynamic_tree_);
        }
    }

    template <class Callback>
    void query_dynamic(const Aabb& aabb, Callback&& callback) const {
        dynamic_tree_.query(aabb, [&](AabbTree::NodeId node) {
            return callback(
                shape(static_cast<ProxyId>(dynamic_tree_.user_data(node))));
        });
    }

    template <class Callback>
    void query_static(const Aabb& aabb, Callback&& callback) const {
        bool wants_more = true;
        const auto visit = [&](const AabbTree& tree) {
            tree.query(aabb, [&](AabbTree::NodeId node) {
                wants_more =
                    callback(shape(static_cast<ProxyId>(tree.user_data(node))));
                return wants_more;
            });
        };
        visit(static_tree_);
        if (wants_more) {
            visit(kinematic_tree_);
        }
    }

    template <class Callback>
    void ray_cast(Vec3 origin, Vec3 translation, float max_fraction,
                  Callback&& callback) const {
        max_fraction = dynamic_tree_.ray_cast(
            origin, translation, max_fraction,
            [&](AabbTree::NodeId node, float fraction) {
                const ProxyId proxy =
                    static_cast<ProxyId>(dynamic_tree_.user_data(node));
                return callback(shape(proxy), fraction);
            });
        max_fraction = static_tree_.ray_cast(
            origin, translation, max_fraction,
            [&](AabbTree::NodeId node, float fraction) {
                const ProxyId proxy =
                    static_cast<ProxyId>(static_tree_.user_data(node));
                return callback(shape(proxy), fraction);
            });
        static_cast<void>(kinematic_tree_.ray_cast(
            origin, translation, max_fraction,
            [&](AabbTree::NodeId node, float fraction) {
                const ProxyId proxy =
                    static_cast<ProxyId>(kinematic_tree_.user_data(node));
                return callback(shape(proxy), fraction);
            }));
    }

  private:
    struct Proxy {
        ShapeRef ref{};
        Aabb fat_aabb{};
        AabbTree::NodeId node{AabbTree::null_node};
        bool is_static{};
        bool kinematic{};
        bool moved{};
        bool alive{};
    };

    [[nodiscard]] AabbTree& tree_of(const Proxy& proxy) noexcept;
    void buffer_move(ProxyId id);

    std::vector<Proxy> proxies_;
    std::vector<ProxyId> free_;
    std::vector<ProxyId> move_buffer_;
    AabbTree static_tree_;
    AabbTree kinematic_tree_;
    AabbTree dynamic_tree_;
};

} // namespace voxel
