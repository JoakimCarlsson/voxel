#pragma once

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
