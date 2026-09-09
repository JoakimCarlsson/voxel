#pragma once

#include <array>
#include <cstdint>
#include <vector>
#include <voxel/math.hpp>

namespace voxel {

class AabbTree final {
  public:
    using NodeId = std::int32_t;
    static constexpr NodeId null_node = -1;

    [[nodiscard]] NodeId create_proxy(const Aabb& aabb,
                                      std::uint32_t user_data);
    void destroy_proxy(NodeId proxy);
    void move_proxy(NodeId proxy, const Aabb& aabb);

    [[nodiscard]] const Aabb& aabb(NodeId proxy) const noexcept {
        return nodes_[static_cast<std::size_t>(proxy)].aabb;
    }
    [[nodiscard]] std::uint32_t user_data(NodeId proxy) const noexcept {
        return nodes_[static_cast<std::size_t>(proxy)].user_data;
    }
    [[nodiscard]] std::size_t proxy_count() const noexcept {
        return proxy_count_;
    }
    [[nodiscard]] std::int32_t height() const noexcept;

    template <class Callback>
    void query(const Aabb& aabb, Callback&& callback) const {
        std::vector<NodeId> stack;
        stack.reserve(64);
        stack.push_back(root_);
        while (!stack.empty()) {
            const NodeId id = stack.back();
            stack.pop_back();
            if (id == null_node) {
                continue;
            }
            const Node& node = nodes_[static_cast<std::size_t>(id)];
            if (!overlaps(node.aabb, aabb)) {
                continue;
            }
            if (node.is_leaf()) {
                if (!callback(id)) {
                    return;
                }
            } else {
                stack.push_back(node.child1);
                stack.push_back(node.child2);
            }
        }
    }

    template <class Callback>
    [[nodiscard]] float ray_cast(Vec3 origin, Vec3 translation,
                                 float max_fraction,
                                 Callback&& callback) const {
        std::array<NodeId, 256> stack{};
        std::size_t count = 0;
        stack[count++] = root_;
        while (count > 0) {
            const NodeId id = stack[--count];
            if (id == null_node) {
                continue;
            }
            const Node& current = node(id);
            float entry_fraction{};
            if (!ray_intersects(current.aabb, origin, translation, max_fraction,
                                entry_fraction)) {
                continue;
            }
            if (current.is_leaf()) {
                const float candidate = callback(id, max_fraction);
                if (candidate >= 0.0F && candidate <= max_fraction) {
                    max_fraction = candidate;
                }
                if (max_fraction == 0.0F) {
                    return max_fraction;
                }
                continue;
            }

            float entry1{};
            float entry2{};
            const bool hit1 = ray_intersects(node(current.child1).aabb, origin,
                                             translation, max_fraction, entry1);
            const bool hit2 = ray_intersects(node(current.child2).aabb, origin,
                                             translation, max_fraction, entry2);
            if (hit1 && hit2) {
                const bool first_is_nearer = entry1 <= entry2;
                stack[count++] =
                    first_is_nearer ? current.child2 : current.child1;
                stack[count++] =
                    first_is_nearer ? current.child1 : current.child2;
            } else if (hit1) {
                stack[count++] = current.child1;
            } else if (hit2) {
                stack[count++] = current.child2;
            }
        }
        return max_fraction;
    }

  private:
    struct Node {
        Aabb aabb{};
        std::uint32_t user_data{};
        NodeId parent{null_node};
        NodeId child1{null_node};
        NodeId child2{null_node};
        std::int32_t height{};

        [[nodiscard]] bool is_leaf() const noexcept {
            return child1 == null_node;
        }
    };

    [[nodiscard]] NodeId allocate_node();
    void free_node(NodeId id);
    void insert_leaf(NodeId leaf);
    void remove_leaf(NodeId leaf);
    [[nodiscard]] NodeId balance(NodeId id);
    [[nodiscard]] static bool ray_intersects(const Aabb& aabb, Vec3 origin,
                                             Vec3 translation,
                                             float max_fraction,
                                             float& entry_fraction) noexcept;
    [[nodiscard]] Node& node(NodeId id) noexcept {
        return nodes_[static_cast<std::size_t>(id)];
    }
    [[nodiscard]] const Node& node(NodeId id) const noexcept {
        return nodes_[static_cast<std::size_t>(id)];
    }

    std::vector<Node> nodes_;
    std::vector<NodeId> free_list_;
    NodeId root_{null_node};
    std::size_t proxy_count_{};
};

} // namespace voxel
