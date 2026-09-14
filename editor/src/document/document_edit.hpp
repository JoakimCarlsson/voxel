#pragma once

#include <filesystem>
#include <optional>
#include <string>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>

namespace voxel::editor {

[[nodiscard]] Aabb marker_bounds() noexcept;
[[nodiscard]] Aabb transformed_bounds(const Transform& transform,
                                      const Aabb& local) noexcept;

[[nodiscard]] Aabb entity_local_bounds(const ComponentRegistry& registry,
                                       AssetLibrary& assets,
                                       const EntityRecord& entity);
[[nodiscard]] Aabb node_local_bounds(const ComponentRegistry& registry,
                                     AssetLibrary& assets,
                                     const EntityDocument& document, Guid node);
[[nodiscard]] Aabb node_subtree_local_bounds(const ComponentRegistry& registry,
                                             AssetLibrary& assets,
                                             const EntityDocument& document,
                                             Guid node);
[[nodiscard]] Vec3 node_pivot(const ComponentRegistry& registry,
                              AssetLibrary& assets,
                              const EntityDocument& document, Guid node);

struct ComponentEdit {
    EntityRecord entity;
    std::vector<std::string> changed;
    std::string error;

    [[nodiscard]] bool ok() const noexcept {
        return error.empty();
    }
};

[[nodiscard]] ComponentEdit added_component(const EntityRecord& entity,
                                            const ComponentTypeDescriptor& type,
                                            const ComponentRegistry& registry);
[[nodiscard]] ComponentEdit removed_component(const EntityRecord& entity,
                                              Guid component,
                                              const ComponentRegistry& registry,
                                              bool with_dependents);

struct OverrideDiagnostic {
    PropertyOverride value{};
    std::string message;
};

[[nodiscard]] std::vector<OverrideDiagnostic>
orphaned_overrides(const PrefabInstanceRecord& instance,
                   const EntityDocument& source,
                   const ComponentRegistry& registry);

[[nodiscard]] bool changed_on_disk(const std::filesystem::path& path,
                                   std::filesystem::file_time_type opened_at);

void preview_node_transform(class Document& document, Guid node,
                            const Transform& transform);
void commit_node_transform(class Document& document, Guid node,
                           const Transform& before, const Transform& after,
                           const char* name);

[[nodiscard]] EntityRecord vox_entity(const ComponentRegistry& registry,
                                      std::string name,
                                      const AssetReference& model);
[[nodiscard]] PrefabInstanceRecord
prefab_instance(std::string name, const AssetReference& prefab);

} // namespace voxel::editor
