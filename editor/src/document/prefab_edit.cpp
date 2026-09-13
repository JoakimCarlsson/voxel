#include "document/prefab_edit.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <span>
#include <utility>

namespace voxel::editor {
namespace {

constexpr std::int32_t no_node = -1;
constexpr std::int32_t max_depth = 4096;

[[nodiscard]] std::vector<std::int32_t> parents_of(const Prefab& prefab) {
    const std::span<const PrefabNode> nodes = prefab.nodes();
    std::vector<std::int32_t> parents;
    parents.reserve(nodes.size());
    for (const PrefabNode& node : nodes) {
        parents.push_back(node.parent);
    }
    return parents;
}

void visit_depth_first(const std::vector<std::int32_t>& parents,
                       std::int32_t parent, std::vector<std::int32_t>& order) {
    const auto count = static_cast<std::int32_t>(parents.size());
    for (std::int32_t index = 0; index < count; ++index) {
        if (parents[static_cast<std::size_t>(index)] != parent) {
            continue;
        }
        order.push_back(index);
        visit_depth_first(parents, index, order);
    }
}

struct RebuildPlan {
    std::vector<std::int32_t> parents;
    std::vector<std::int32_t> order;
};

[[nodiscard]] Prefab rebuilt(const Prefab& prefab, const RebuildPlan& plan) {
    const std::vector<std::int32_t>& parents = plan.parents;
    const std::vector<std::int32_t>& order = plan.order;
    std::vector<std::int32_t> remapped(prefab.nodes().size(), no_node);
    for (std::size_t position = 0; position < order.size(); ++position) {
        remapped[static_cast<std::size_t>(order[position])] =
            static_cast<std::int32_t>(position);
    }
    Prefab result;
    for (const std::int32_t source : order) {
        PrefabNode node = prefab.nodes()[static_cast<std::size_t>(source)];
        const std::int32_t parent = parents[static_cast<std::size_t>(source)];
        node.parent =
            parent < 0 ? no_node : remapped[static_cast<std::size_t>(parent)];
        static_cast<void>(result.add_node(std::move(node)));
    }
    return result;
}

} // namespace

bool is_valid_node(const Prefab& prefab, std::int32_t index) noexcept {
    return index >= 0 &&
           static_cast<std::size_t>(index) < prefab.nodes().size();
}

std::vector<std::int32_t> child_nodes(const Prefab& prefab,
                                      std::int32_t parent) {
    std::vector<std::int32_t> children;
    const std::span<const PrefabNode> nodes = prefab.nodes();
    for (std::size_t index = 0; index < nodes.size(); ++index) {
        if (nodes[index].parent == parent) {
            children.push_back(static_cast<std::int32_t>(index));
        }
    }
    return children;
}

std::vector<std::int32_t> subtree_nodes(const Prefab& prefab,
                                        std::int32_t root) {
    std::vector<std::int32_t> result;
    if (!is_valid_node(prefab, root)) {
        return result;
    }
    result.push_back(root);
    const std::span<const PrefabNode> nodes = prefab.nodes();
    for (std::size_t index = 0; index < nodes.size(); ++index) {
        const std::int32_t parent = nodes[index].parent;
        if (parent < 0) {
            continue;
        }
        if (std::ranges::find(result, parent) != result.end()) {
            result.push_back(static_cast<std::int32_t>(index));
        }
    }
    return result;
}

bool is_ancestor(const Prefab& prefab, std::int32_t ancestor,
                 std::int32_t node) noexcept {
    if (ancestor < 0 || ancestor == node) {
        return true;
    }
    std::int32_t current = node;
    for (std::int32_t depth = 0; depth < max_depth; ++depth) {
        if (!is_valid_node(prefab, current)) {
            return false;
        }
        if (current == ancestor) {
            return true;
        }
        current = prefab.nodes()[static_cast<std::size_t>(current)].parent;
    }
    return false;
}

std::int32_t node_depth(const Prefab& prefab, std::int32_t node) noexcept {
    std::int32_t depth = 0;
    std::int32_t current = node;
    while (is_valid_node(prefab, current) && depth < max_depth) {
        current = prefab.nodes()[static_cast<std::size_t>(current)].parent;
        if (current < 0) {
            break;
        }
        ++depth;
    }
    return depth;
}

Transform global_transform(const Prefab& prefab, std::int32_t node) noexcept {
    if (!is_valid_node(prefab, node)) {
        return {};
    }
    Transform result = prefab.nodes()[static_cast<std::size_t>(node)].transform;
    std::int32_t current =
        prefab.nodes()[static_cast<std::size_t>(node)].parent;
    for (std::int32_t depth = 0; depth < max_depth && current >= 0; ++depth) {
        if (!is_valid_node(prefab, current)) {
            break;
        }
        const PrefabNode& parent =
            prefab.nodes()[static_cast<std::size_t>(current)];
        result = parent.transform * result;
        current = parent.parent;
    }
    return result;
}

std::vector<std::int32_t> tree_order(const Prefab& prefab) {
    std::vector<std::int32_t> order;
    order.reserve(prefab.nodes().size());
    visit_depth_first(parents_of(prefab), no_node, order);
    return order;
}

std::vector<std::int32_t> selection_roots(const Prefab& prefab,
                                          std::span<const std::int32_t> nodes) {
    std::vector<std::int32_t> roots;
    for (const std::int32_t node : tree_order(prefab)) {
        if (std::ranges::find(nodes, node) == nodes.end()) {
            continue;
        }
        const bool nested =
            std::ranges::any_of(roots, [&prefab, node](std::int32_t root) {
                return is_ancestor(prefab, root, node);
            });
        if (!nested) {
            roots.push_back(node);
        }
    }
    return roots;
}

Prefab removed_node(const Prefab& prefab, std::int32_t node) {
    const std::array<std::int32_t, 1> one{node};
    return removed_nodes(prefab, one);
}

Prefab removed_nodes(const Prefab& prefab,
                     std::span<const std::int32_t> nodes) {
    std::vector<std::int32_t> removed;
    for (const std::int32_t root : selection_roots(prefab, nodes)) {
        for (const std::int32_t node : subtree_nodes(prefab, root)) {
            removed.push_back(node);
        }
    }
    if (removed.empty()) {
        return prefab;
    }
    const std::vector<std::int32_t> parents = parents_of(prefab);
    std::vector<std::int32_t> order;
    order.reserve(prefab.nodes().size());
    for (std::int32_t index = 0;
         index < static_cast<std::int32_t>(prefab.nodes().size()); ++index) {
        if (std::ranges::find(removed, index) == removed.end()) {
            order.push_back(index);
        }
    }
    return rebuilt(prefab, RebuildPlan{parents, order});
}

Prefab extracted_nodes(const Prefab& prefab,
                       std::span<const std::int32_t> nodes) {
    Prefab fragment;
    std::vector<std::int32_t> remapped(prefab.nodes().size(), no_node);
    for (const std::int32_t root : selection_roots(prefab, nodes)) {
        for (const std::int32_t source : subtree_nodes(prefab, root)) {
            PrefabNode node = prefab.nodes()[static_cast<std::size_t>(source)];
            node.parent = source == root
                              ? no_node
                              : remapped[static_cast<std::size_t>(node.parent)];
            remapped[static_cast<std::size_t>(source)] =
                fragment.add_node(std::move(node));
        }
    }
    return fragment;
}

std::vector<std::int32_t>
inserted_prefab(Prefab& prefab, const Prefab& fragment, std::int32_t parent) {
    const std::span<const PrefabNode> sources = fragment.nodes();
    std::vector<std::int32_t> added(sources.size(), no_node);
    for (std::size_t index = 0; index < sources.size(); ++index) {
        const PrefabNode& source = sources[index];
        const std::int32_t target =
            source.parent < 0 ? parent
                              : added[static_cast<std::size_t>(source.parent)];
        added[index] = appended_node(prefab, source, target);
    }
    return added;
}

Prefab reparented_node(const Prefab& prefab, std::int32_t node,
                       std::int32_t parent) {
    if (!is_valid_node(prefab, node) || node == parent) {
        return prefab;
    }
    if (parent >= 0 && !is_valid_node(prefab, parent)) {
        return prefab;
    }
    if (parent >= 0 && is_ancestor(prefab, node, parent)) {
        return prefab;
    }
    std::vector<std::int32_t> parents = parents_of(prefab);
    const Transform global = global_transform(prefab, node);
    parents[static_cast<std::size_t>(node)] = parent;

    std::vector<std::int32_t> order;
    order.reserve(prefab.nodes().size());
    visit_depth_first(parents, no_node, order);
    Prefab result = rebuilt(prefab, RebuildPlan{parents, order});

    const Transform parent_global =
        parent < 0 ? Transform{} : global_transform(prefab, parent);
    const Transform local =
        Transform{inverse(parent_global.basis),
                  inverse(parent_global.basis) * -parent_global.origin} *
        global;
    const std::int32_t moved = static_cast<std::int32_t>(
        std::ranges::find(order, node) - order.begin());
    if (is_valid_node(result, moved)) {
        PrefabNode updated = result.nodes()[static_cast<std::size_t>(moved)];
        updated.transform = local;
        result.set_node(moved, std::move(updated));
    }
    return result;
}

std::int32_t appended_node(Prefab& prefab, PrefabNode node,
                           std::int32_t parent) {
    node.parent = is_valid_node(prefab, parent) ? parent : no_node;
    node.name = unique_node_name(prefab, node.name);
    return prefab.add_node(std::move(node));
}

std::string unique_node_name(const Prefab& prefab, std::string_view wanted) {
    std::string base{wanted.empty() ? std::string_view{"Node"} : wanted};
    if (prefab.find(base) < 0) {
        return base;
    }
    for (int suffix = 2; suffix < 10000; ++suffix) {
        std::string candidate = base + " " + std::to_string(suffix);
        if (prefab.find(candidate) < 0) {
            return candidate;
        }
    }
    return base;
}

} // namespace voxel::editor
