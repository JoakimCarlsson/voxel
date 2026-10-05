#pragma once

#include "authoring/document.hpp"

#include <optional>
#include <string>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_asset.hpp>
#include <voxel/scene_realization.hpp>

namespace voxel::authoring {

/** @brief Returns the neutral environment used when a document's own lighting
 * is not shown. */
[[nodiscard]] EnvironmentSettings editor_environment();

/**
 * @brief Applies a scene document's environment to the scene, or the editor
 * environment for other documents or when scene lighting is off.
 * @param scene Scene to configure.
 * @param document Document being previewed; may be null.
 * @param scene_lighting Whether to use the document's authored environment.
 */
void apply_preview_environment(Scene& scene, const Document* document,
                               bool scene_lighting);

/** @brief Realizes a document into a scene for display and maps between
 * document nodes and scene entities. */
class Preview final {
  public:
    /**
     * @brief Creates a preview that resolves assets and component adapters from
     * the given library and registry, which must outlive it.
     * @param assets Asset library.
     * @param registry Component registry.
     */
    Preview(AssetLibrary& assets, const ComponentRegistry& registry);

    /**
     * @brief Destroys the previous realization and realizes the document; a
     * failure is stored in error and leaves the scene cleared.
     * @param scene Scene to realize into.
     * @param document Document to realize.
     */
    void rebuild(Scene& scene, const Document& document);
    /**
     * @brief Destroys the realization and marks the preview as not built.
     * @param scene Scene the realization lives in.
     */
    void clear(Scene& scene);
    /**
     * @brief Copies a node's transform, name, active flag and component state
     * onto its realized entity without rebuilding.
     * @param scene Scene holding the entity.
     * @param document Document holding the node.
     * @param node Node to synchronize; unknown nodes are ignored.
     */
    void sync_node(Scene& scene, const Document& document, Guid node) const;

    /** @brief Returns the root entity of the realization. */
    [[nodiscard]] EntityHandle root() const noexcept;
    /**
     * @brief Returns the entity realized for a node, or an invalid handle.
     * @param node Document node.
     */
    [[nodiscard]] EntityHandle entity_for(Guid node) const noexcept;
    /**
     * @brief Returns the node an entity was realized from (the first instance
     * for prefab content), or an invalid Guid.
     * @param entity Scene entity.
     */
    [[nodiscard]] Guid node_for(EntityHandle entity) const noexcept;
    /** @brief Returns the message of the last failed rebuild, or an empty
     * string. */
    [[nodiscard]] const std::string& error() const noexcept;
    /** @brief Tells whether the document is currently realized. */
    [[nodiscard]] bool built() const noexcept;

    /**
     * @brief Computes a node's world-space bounds.
     * @param document Document holding the node.
     * @param node Node to measure.
     * @return The bounds, or nullopt when the node is unknown or has no extent.
     */
    [[nodiscard]] std::optional<Aabb> node_bounds(const Document& document,
                                                  Guid node) const;
    /**
     * @brief Computes the merged world-space bounds of every node in the
     * document.
     * @param document Document to measure.
     * @return The bounds, or nullopt when nothing has extent.
     */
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
