#pragma once

#include <span>
#include <string>
#include <vector>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/handle.hpp>
#include <voxel/scene_asset.hpp>
#include <voxel/voxel_body.hpp>

namespace voxel {

class AssetLibrary;
class Scene;

/** Options for realizing a document into a scene. */
struct RealizeConfig {
    std::string name{"Prefab"};
    Transform transform{};
    EntityHandle parent{};
    bool create_root{true};
    bool activate_camera{false};
};

/** An entity created from a document, keyed by its Guid and prefab instance
 * path. */
struct RealizedEntity {
    std::vector<Guid> instances;
    Guid entity{};
    EntityHandle handle{};
};

/** A behaviour component record deferred for the runtime, with its entity. */
struct RealizedBehavior {
    std::vector<Guid> instances;
    Guid entity{};
    EntityHandle handle{};
    ComponentRecord record;
};

/** Everything created by realizing a document. */
struct Realization {
    EntityHandle root{};
    std::vector<RealizedEntity> entities;
    std::vector<RealizedBehavior> behaviors;
    std::vector<CameraHandle> cameras;
    std::vector<std::string> diagnostics;
};

/** The scene, assets and registry a realization works with. */
struct RealizeInput {
    Scene& scene;
    AssetLibrary& assets;
    const ComponentRegistry& registry;
};

/**
 * @brief Creates the document's entities and components in the scene.
 * @param config Root entity, parent and camera options.
 * @throws Whatever creation throws, after destroying the entities created so
 * far.
 */
[[nodiscard]] Realization realize_document(const RealizeInput& input,
                                           const EntityDocument& document,
                                           const RealizeConfig& config);
/** @brief Applies the scene's environment, acoustics, physics and destruction
 * settings, realizes its content and selects its starting camera. */
[[nodiscard]] Realization realize_scene(const RealizeInput& input,
                                        const SceneAsset& asset);
/** @brief Destroys the realization's root entity, or its top-level entities
 * when it has no root. */
void destroy_realization(Scene& scene, const Realization& realization);

/**
 * @param instances Prefab instance path of the entity.
 * @param entity Guid of the entity in its document.
 * @return The realized entity, or an invalid handle when none matches.
 */
[[nodiscard]] EntityHandle realized_entity(const Realization& realization,
                                           std::span<const Guid> instances,
                                           Guid entity) noexcept;
/**
 * @brief Resolves a reference whose instance path is relative to a context
 * path.
 * @return The realized entity, or an invalid handle when none matches.
 */
[[nodiscard]] EntityHandle
resolve_entity_reference(const Realization& realization,
                         std::span<const Guid> context,
                         const EntityReference& reference);

/** @brief Gives the entity a voxel body, moving the voxels of an existing grid
 * into it; does nothing when it has one. */
void attach_voxel_body(Scene& scene, EntityHandle entity,
                       const VoxelBodyConfig& config);
/** @brief Replaces the entity's voxel body with a plain voxel grid holding the
 * same voxels; does nothing when it has no body. */
void detach_voxel_body(Scene& scene, EntityHandle entity);

} // namespace voxel
