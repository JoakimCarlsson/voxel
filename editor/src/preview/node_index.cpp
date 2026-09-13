#include "preview/node_index.hpp"

#include <exception>

namespace voxel::editor {
namespace {

constexpr std::size_t max_instance_depth = 32;

[[nodiscard]] std::size_t count_nodes(AssetLibrary& assets,
                                      const Prefab& prefab, std::size_t depth) {
    if (depth > max_instance_depth) {
        return 0;
    }
    std::size_t total = 0;
    for (const PrefabNode& node : prefab.nodes()) {
        ++total;
        if (node.kind != PrefabNodeKind::Instance || node.instance.empty()) {
            continue;
        }
        try {
            total +=
                count_nodes(assets, assets.prefab(node.instance), depth + 1);
        } catch (const std::exception&) {
            return total;
        }
    }
    return total;
}

} // namespace

std::size_t instantiated_node_count(AssetLibrary& assets,
                                    const Prefab& prefab) {
    return count_nodes(assets, prefab, 0);
}

std::vector<EntityHandle>
map_prefab_nodes(AssetLibrary& assets, const Prefab& prefab,
                 std::span<const EntityHandle> instance_entities) {
    std::vector<EntityHandle> mapped(prefab.nodes().size(), EntityHandle{});
    std::size_t cursor = 1;
    for (std::size_t index = 0; index < prefab.nodes().size(); ++index) {
        if (cursor >= instance_entities.size()) {
            break;
        }
        mapped[index] = instance_entities[cursor];
        ++cursor;
        const PrefabNode& node = prefab.nodes()[index];
        if (node.kind != PrefabNodeKind::Instance || node.instance.empty()) {
            continue;
        }
        try {
            cursor += count_nodes(assets, assets.prefab(node.instance), 1);
        } catch (const std::exception&) {
            break;
        }
    }
    return mapped;
}

} // namespace voxel::editor
