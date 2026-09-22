#pragma once

#include "document/command.hpp"

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel::authoring {

[[nodiscard]] Vec3 euler_degrees_from_basis(const Basis& basis) noexcept;
[[nodiscard]] Basis basis_from_euler_degrees(Vec3 euler) noexcept;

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

void set_instance_override(class Document& document, Guid node,
                           const ComponentTarget& target,
                           const std::string& property,
                           const PropertyValue& value);
void clear_instance_override(class Document& document, Guid node,
                             const ComponentTarget& target,
                             const std::string& property);
void clear_instance_overrides(class Document& document, Guid node);
[[nodiscard]] bool merge_overrides(const PrefabInstanceRecord& instance,
                                   EntityDocument& source);
[[nodiscard]] std::vector<Guid> unpack_instance(class Document& document,
                                                Guid node,
                                                const EntityDocument& source,
                                                std::string& error);

struct PrefabExtract {
    PrefabAsset asset;
    std::string error;

    [[nodiscard]] bool ok() const noexcept {
        return error.empty();
    }
};

[[nodiscard]] PrefabExtract extracted_prefab(const EntityDocument& document,
                                             std::span<const Guid> nodes);

[[nodiscard]] bool changed_on_disk(const std::filesystem::path& path,
                                   std::filesystem::file_time_type opened_at);

enum class ReloadOutcome : std::uint8_t {
    Unchanged,
    Reloaded,
    Conflict,
    Failed,
};

[[nodiscard]] ReloadOutcome reload_document(class Document& document,
                                            std::string& message);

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

// One typed leaf of the Create menu, named and grouped by its component.
struct CreateEntry {
    std::string category;
    std::string label;
    std::string type;
};

[[nodiscard]] std::vector<CreateEntry>
create_entries(const ComponentRegistry& registry);

[[nodiscard]] Guid interface_parent(const EntityDocument& document,
                                    const ComponentRegistry& registry,
                                    Guid selected);
[[nodiscard]] Guid creation_parent(const EntityDocument& document,
                                   const ComponentRegistry& registry,
                                   Guid selected, std::string_view type,
                                   bool as_child);

struct EntityRequest {
    Guid parent{};
    std::string type;
    std::string name;
};

[[nodiscard]] Guid create_entity(class Document& document,
                                 const ComponentRegistry& registry,
                                 const EntityRequest& request,
                                 std::string& error);
void rename_node(class Document& document, Guid node,
                 const std::string& wanted);
void remove_nodes(class Document& document, std::span<const Guid> nodes,
                  std::string name);
[[nodiscard]] Guid create_empty_parent(class Document& document,
                                       std::span<const Guid> nodes);
void move_nodes(class Document& document, std::span<const Guid> nodes,
                Guid parent, std::size_t index);
void set_nodes_active(class Document& document, std::span<const Guid> nodes,
                      bool active);
[[nodiscard]] std::vector<Guid> insert_nodes(class Document& document,
                                             const EntityDocument& source,
                                             Guid parent, const char* name);
// Component-level edits behind the inspector's header menu. Each applies one
// undo entry, and each is a no-op when the component is gone.
void set_component_enabled(class Document& document,
                           const ComponentTarget& target, bool enabled);
void reset_component(class Document& document,
                     const ComponentRegistry& registry,
                     const ComponentTarget& target);
void move_component(class Document& document, const ComponentTarget& target,
                    std::ptrdiff_t delta);
[[nodiscard]] bool paste_component_values(class Document& document,
                                          const ComponentTarget& target,
                                          const ComponentRecord& source,
                                          std::string& error);

[[nodiscard]] Guid instantiate_asset(class Document& document,
                                     const ComponentRegistry& registry,
                                     const AssetLibrary& assets,
                                     const std::string& relative, Guid parent,
                                     std::string& error);

} // namespace voxel::authoring
