#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/handle.hpp>
#include <voxel/prefab.hpp>

namespace voxel::editor {

[[nodiscard]] std::size_t instantiated_node_count(AssetLibrary& assets,
                                                  const Prefab& prefab);

[[nodiscard]] std::vector<EntityHandle>
map_prefab_nodes(AssetLibrary& assets, const Prefab& prefab,
                 std::span<const EntityHandle> instance_entities);

} // namespace voxel::editor
