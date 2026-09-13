#pragma once

#include "document/document.hpp"

#include <cstdint>
#include <optional>
#include <string>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/prefab_instance.hpp>
#include <voxel/scene.hpp>

namespace voxel::editor {

[[nodiscard]] Aabb node_local_bounds(AssetLibrary& assets,
                                     const PrefabNode& node);
[[nodiscard]] Aabb node_subtree_local_bounds(AssetLibrary& assets,
                                             const Prefab& prefab,
                                             std::int32_t node);
[[nodiscard]] Vec3 node_pivot(AssetLibrary& assets, const Prefab& prefab,
                              std::int32_t node);

class Preview final {
  public:
    explicit Preview(AssetLibrary& assets);

    void rebuild(Scene& scene, const Document& document);
    void clear(Scene& scene);
    void sync_node(Scene& scene, const Document& document,
                   std::int32_t node) const;

    [[nodiscard]] EntityHandle root() const noexcept;
    [[nodiscard]] EntityHandle entity_for(std::int32_t node) const noexcept;
    [[nodiscard]] std::int32_t node_for(EntityHandle entity) const noexcept;
    [[nodiscard]] const std::string& error() const noexcept;
    [[nodiscard]] bool built() const noexcept;

    [[nodiscard]] std::optional<Aabb> node_bounds(const Document& document,
                                                  std::int32_t node) const;
    [[nodiscard]] std::optional<Aabb>
    document_bounds(const Document& document) const;

  private:
    AssetLibrary* assets_{};
    PrefabInstance instance_{};
    std::vector<EntityHandle> node_entities_;
    std::string error_;
    bool built_{false};
};

} // namespace voxel::editor
