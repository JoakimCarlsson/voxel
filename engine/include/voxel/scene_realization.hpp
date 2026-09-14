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

struct RealizeConfig {
    std::string name{"Prefab"};
    Transform transform{};
    EntityHandle parent{};
    bool create_root{true};
    bool activate_camera{false};
};

struct RealizedEntity {
    std::vector<Guid> instances;
    Guid entity{};
    EntityHandle handle{};
};

struct RealizedBehavior {
    std::vector<Guid> instances;
    Guid entity{};
    EntityHandle handle{};
    ComponentRecord record;
};

struct Realization {
    EntityHandle root{};
    std::vector<RealizedEntity> entities;
    std::vector<RealizedBehavior> behaviors;
    std::vector<CameraHandle> cameras;
    std::vector<std::string> diagnostics;
};

struct RealizeInput {
    Scene& scene;
    AssetLibrary& assets;
    const ComponentRegistry& registry;
};

[[nodiscard]] Realization realize_document(const RealizeInput& input,
                                           const EntityDocument& document,
                                           const RealizeConfig& config);
[[nodiscard]] Realization realize_scene(const RealizeInput& input,
                                        const SceneAsset& asset);
void destroy_realization(Scene& scene, const Realization& realization);

[[nodiscard]] EntityHandle realized_entity(const Realization& realization,
                                           std::span<const Guid> instances,
                                           Guid entity) noexcept;
[[nodiscard]] EntityHandle
resolve_entity_reference(const Realization& realization,
                         std::span<const Guid> context,
                         const EntityReference& reference);

void attach_voxel_body(Scene& scene, EntityHandle entity,
                       const VoxelBodyConfig& config);
void detach_voxel_body(Scene& scene, EntityHandle entity);

} // namespace voxel
