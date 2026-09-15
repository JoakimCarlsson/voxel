#pragma once

#include "document/document.hpp"

#include <optional>
#include <string>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_asset.hpp>
#include <voxel/scene_realization.hpp>

namespace voxel::authoring {

[[nodiscard]] EnvironmentSettings editor_environment();

void apply_preview_environment(Scene& scene, const Document* document,
                               bool scene_lighting);

class Preview final {
  public:
    Preview(AssetLibrary& assets, const ComponentRegistry& registry);

    void rebuild(Scene& scene, const Document& document);
    void clear(Scene& scene);
    void sync_node(Scene& scene, const Document& document, Guid node) const;

    [[nodiscard]] EntityHandle root() const noexcept;
    [[nodiscard]] EntityHandle entity_for(Guid node) const noexcept;
    [[nodiscard]] Guid node_for(EntityHandle entity) const noexcept;
    [[nodiscard]] const std::string& error() const noexcept;
    [[nodiscard]] bool built() const noexcept;

    [[nodiscard]] std::optional<Aabb> node_bounds(const Document& document,
                                                  Guid node) const;
    [[nodiscard]] std::optional<Aabb>
    document_bounds(const Document& document) const;

  private:
    AssetLibrary* assets_{};
    const ComponentRegistry* registry_{};
    Realization realization_{};
    std::string error_;
    bool built_{false};
};

} // namespace voxel::authoring
