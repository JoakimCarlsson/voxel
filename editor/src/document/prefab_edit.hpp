#pragma once

#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/prefab.hpp>

namespace voxel::editor {

[[nodiscard]] bool is_valid_node(const Prefab& prefab,
                                 std::int32_t index) noexcept;
[[nodiscard]] std::vector<std::int32_t> child_nodes(const Prefab& prefab,
                                                    std::int32_t parent);
[[nodiscard]] std::vector<std::int32_t> subtree_nodes(const Prefab& prefab,
                                                      std::int32_t root);
[[nodiscard]] bool is_ancestor(const Prefab& prefab, std::int32_t ancestor,
                               std::int32_t node) noexcept;
[[nodiscard]] std::int32_t node_depth(const Prefab& prefab,
                                      std::int32_t node) noexcept;
[[nodiscard]] Transform global_transform(const Prefab& prefab,
                                         std::int32_t node) noexcept;

[[nodiscard]] std::vector<std::int32_t> tree_order(const Prefab& prefab);
[[nodiscard]] std::vector<std::int32_t>
selection_roots(const Prefab& prefab, std::span<const std::int32_t> nodes);

[[nodiscard]] Prefab removed_node(const Prefab& prefab, std::int32_t node);
[[nodiscard]] Prefab removed_nodes(const Prefab& prefab,
                                   std::span<const std::int32_t> nodes);
[[nodiscard]] Prefab extracted_nodes(const Prefab& prefab,
                                     std::span<const std::int32_t> nodes);
[[nodiscard]] std::vector<std::int32_t>
inserted_prefab(Prefab& prefab, const Prefab& fragment, std::int32_t parent);
[[nodiscard]] Prefab reparented_node(const Prefab& prefab, std::int32_t node,
                                     std::int32_t parent);
[[nodiscard]] std::int32_t appended_node(Prefab& prefab, PrefabNode node,
                                         std::int32_t parent);
[[nodiscard]] std::string unique_node_name(const Prefab& prefab,
                                           std::string_view wanted);

} // namespace voxel::editor
