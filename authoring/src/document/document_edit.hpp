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

/**
 * @brief Converts a rotation basis to Euler angles in degrees.
 * @param basis Rotation basis.
 * @return Euler angles in degrees as x, y, z.
 */
[[nodiscard]] Vec3 euler_degrees_from_basis(const Basis& basis) noexcept;
/**
 * @brief Converts Euler angles to a rotation basis, applying x, then y, then z.
 * @param euler Angles in degrees as x, y, z.
 */
[[nodiscard]] Basis basis_from_euler_degrees(Vec3 euler) noexcept;

/** @brief Returns the small cube shown for nodes that have no geometry. */
[[nodiscard]] Aabb marker_bounds() noexcept;
/**
 * @brief Returns the world-space box enclosing a local box after a transform.
 * @param transform Transform from local to world space.
 * @param local Box in local space.
 */
[[nodiscard]] Aabb transformed_bounds(const Transform& transform,
                                      const Aabb& local) noexcept;

/**
 * @brief Returns the merged local bounds of an entity's components, or the
 * marker box when none has extent.
 * @param registry Component registry providing adapters.
 * @param assets Asset library used to measure assets.
 * @param entity Entity to measure.
 */
[[nodiscard]] Aabb entity_local_bounds(const ComponentRegistry& registry,
                                       AssetLibrary& assets,
                                       const EntityRecord& entity);
/**
 * @brief Returns the local bounds of an entity or the prefab behind an
 * instance, or the marker box for unknown nodes.
 * @param registry Component registry providing adapters.
 * @param assets Asset library used to measure assets.
 * @param document Document holding the node.
 * @param node Node to measure.
 */
[[nodiscard]] Aabb node_local_bounds(const ComponentRegistry& registry,
                                     AssetLibrary& assets,
                                     const EntityDocument& document, Guid node);
/**
 * @brief Returns the bounds of a node and all its descendants in the node's own
 * local space.
 * @param registry Component registry providing adapters.
 * @param assets Asset library used to measure assets.
 * @param document Document holding the node.
 * @param node Subtree root.
 */
[[nodiscard]] Aabb node_subtree_local_bounds(const ComponentRegistry& registry,
                                             AssetLibrary& assets,
                                             const EntityDocument& document,
                                             Guid node);
/**
 * @brief Returns the world-space centre of a node's subtree bounds, or the
 * origin for unknown nodes.
 * @param registry Component registry providing adapters.
 * @param assets Asset library used to measure assets.
 * @param document Document holding the node.
 * @param node Node to measure.
 */
[[nodiscard]] Vec3 node_pivot(const ComponentRegistry& registry,
                              AssetLibrary& assets,
                              const EntityDocument& document, Guid node);

/** @brief Result of a component add or remove: the edited entity, the component
 * types that changed and an error when refused. */
struct ComponentEdit {
    EntityRecord entity;
    std::vector<std::string> changed;
    std::string error;

    /** @brief Tells whether the edit was accepted. */
    [[nodiscard]] bool ok() const noexcept {
        return error.empty();
    }
};

/**
 * @brief Adds a component and any missing prerequisites to a copy of the
 * entity.
 * @param entity Entity to edit.
 * @param type Component type to add.
 * @param registry Registry used to resolve prerequisites.
 * @return The edited copy, or an error when the add is not allowed.
 */
[[nodiscard]] ComponentEdit added_component(const EntityRecord& entity,
                                            const ComponentTypeDescriptor& type,
                                            const ComponentRegistry& registry);
/**
 * @brief Removes a component from a copy of the entity.
 * @param entity Entity to edit.
 * @param component Identity of the component to remove.
 * @param registry Registry used to find dependent components.
 * @param with_dependents Also remove components that require this one;
 * otherwise their existence is an error.
 * @return The edited copy, or an error when the component is missing, not
 * removable or required.
 */
[[nodiscard]] ComponentEdit removed_component(const EntityRecord& entity,
                                              Guid component,
                                              const ComponentRegistry& registry,
                                              bool with_dependents);

/** @brief A prefab instance override that no longer matches its source, with
 * the reason. */
struct OverrideDiagnostic {
    PropertyOverride value{};
    std::string message;
};

/**
 * @brief Finds overrides whose entity, component or property is gone from the
 * source prefab or changed type.
 * @param instance Instance holding the overrides.
 * @param source Prefab content the instance refers to.
 * @param registry Registry used to look up property types.
 */
[[nodiscard]] std::vector<OverrideDiagnostic>
orphaned_overrides(const PrefabInstanceRecord& instance,
                   const EntityDocument& source,
                   const ComponentRegistry& registry);

/**
 * @brief Sets or replaces one property override on a prefab instance as one
 * undo entry; unknown instances are ignored.
 * @param document Document holding the instance.
 * @param node Instance node.
 * @param target Overridden component.
 * @param property Property key.
 * @param value Override value.
 */
void set_instance_override(class Document& document, Guid node,
                           const ComponentTarget& target,
                           const std::string& property,
                           const PropertyValue& value);
/**
 * @brief Removes one property override from a prefab instance as one undo
 * entry, when it exists.
 * @param document Document holding the instance.
 * @param node Instance node.
 * @param target Overridden component.
 * @param property Property key.
 */
void clear_instance_override(class Document& document, Guid node,
                             const ComponentTarget& target,
                             const std::string& property);
/**
 * @brief Removes every override from a prefab instance as one undo entry, when
 * it has any.
 * @param document Document holding the instance.
 * @param node Instance node.
 */
void clear_instance_overrides(class Document& document, Guid node);
/**
 * @brief Bakes an instance's overrides into the prefab content.
 * @param instance Instance whose overrides apply.
 * @param source Prefab content to modify.
 * @return True when the content changed.
 */
[[nodiscard]] bool merge_overrides(const PrefabInstanceRecord& instance,
                                   EntityDocument& source);
/**
 * @brief Replaces a prefab instance with copies of its effective content as one
 * undo entry and clears the selection.
 * @param document Document holding the instance.
 * @param node Instance node.
 * @param source Prefab content the instance refers to.
 * @param error Receives the failure description.
 * @return The new root nodes, or empty on failure.
 */
[[nodiscard]] std::vector<Guid> unpack_instance(class Document& document,
                                                Guid node,
                                                const EntityDocument& source,
                                                std::string& error);

/** @brief Result of extracting nodes into a prefab asset, with an error when
 * refused. */
struct PrefabExtract {
    PrefabAsset asset;
    std::string error;

    /** @brief Tells whether the extraction succeeded. */
    [[nodiscard]] bool ok() const noexcept {
        return error.empty();
    }
};

/**
 * @brief Copies the selected subtrees into a new prefab asset, refusing when a
 * reference points outside them.
 * @param document Document holding the nodes.
 * @param nodes Nodes to extract; descendants of other listed nodes are implied.
 */
[[nodiscard]] PrefabExtract extracted_prefab(const EntityDocument& document,
                                             std::span<const Guid> nodes);

/**
 * @brief Tells whether a file's modification time differs from the one recorded
 * when it was opened.
 * @param path File to check; empty paths and missing files are unchanged.
 * @param opened_at Recorded modification time; a default value means unknown.
 */
[[nodiscard]] bool changed_on_disk(const std::filesystem::path& path,
                                   std::filesystem::file_time_type opened_at);

/** @brief Result of checking an open document against its file. */
enum class ReloadOutcome : std::uint8_t {
    Unchanged,
    Reloaded,
    Conflict,
    Failed,
};

/**
 * @brief Reloads a document whose file changed on disk, keeping the selection,
 * unless it has unsaved edits.
 * @param document Document to reload in place.
 * @param message Receives a status line for the user.
 */
[[nodiscard]] ReloadOutcome reload_document(class Document& document,
                                            std::string& message);

/**
 * @brief Sets a node's transform without an undo entry, for live dragging.
 * @param document Document holding the node.
 * @param node Entity or instance node.
 * @param transform Transform to show.
 */
void preview_node_transform(class Document& document, Guid node,
                            const Transform& transform);
/**
 * @brief Records a finished transform edit as one undo entry; nothing happens
 * when the transform is unchanged.
 * @param document Document holding the node.
 * @param node Entity or instance node.
 * @param before Transform before the edit.
 * @param after Transform after the edit.
 * @param name Undo menu label.
 */
void commit_node_transform(class Document& document, Guid node,
                           const Transform& before, const Transform& after,
                           const char* name);

/**
 * @brief Creates an entity with a voxel model component referring to a model.
 * @param registry Component registry.
 * @param name Entity name.
 * @param model Model asset.
 */
[[nodiscard]] EntityRecord vox_entity(const ComponentRegistry& registry,
                                      std::string name,
                                      const AssetReference& model);
/**
 * @brief Creates an instance of a prefab with a new identity.
 * @param name Instance name.
 * @param prefab Prefab asset.
 */
[[nodiscard]] PrefabInstanceRecord
prefab_instance(std::string name, const AssetReference& prefab);

/** @brief One typed leaf of the Create menu, named and grouped by its
 * component. */
struct CreateEntry {
    std::string category;
    std::string label;
    std::string type;
};

/**
 * @brief Lists one Create menu entry for every registered component type.
 * @param registry Component registry.
 */
[[nodiscard]] std::vector<CreateEntry>
create_entries(const ComponentRegistry& registry);

/**
 * @brief Finds the nearest node at or above the selection that carries an
 * interface component.
 * @param document Document holding the nodes.
 * @param registry Component registry.
 * @param selected Node to start from.
 * @return The node, or an invalid Guid.
 */
[[nodiscard]] Guid interface_parent(const EntityDocument& document,
                                    const ComponentRegistry& registry,
                                    Guid selected);
/**
 * @brief Chooses the parent for a new entity: the nearest interface ancestor
 * for interface types, otherwise the selection when as_child is set or the
 * root.
 * @param document Document holding the nodes.
 * @param registry Component registry.
 * @param selected Selected node.
 * @param type Component type being created.
 * @param as_child Whether to create under the selection.
 */
[[nodiscard]] Guid creation_parent(const EntityDocument& document,
                                   const ComponentRegistry& registry,
                                   Guid selected, std::string_view type,
                                   bool as_child);

/** @brief Parameters of an entity to create: parent, optional component type
 * and optional name. */
struct EntityRequest {
    Guid parent{};
    std::string type;
    std::string name;
};

/**
 * @brief Creates an entity with an optional component as one undo entry and
 * selects it.
 * @param document Document to edit.
 * @param registry Component registry.
 * @param request What to create.
 * @param error Receives the failure description.
 * @return The new node, or an invalid Guid on failure.
 */
[[nodiscard]] Guid create_entity(class Document& document,
                                 const ComponentRegistry& registry,
                                 const EntityRequest& request,
                                 std::string& error);
/**
 * @brief Renames an entity or instance as one undo entry; empty or unchanged
 * names are ignored.
 * @param document Document holding the node.
 * @param node Node to rename.
 * @param wanted New name.
 */
void rename_node(class Document& document, Guid node,
                 const std::string& wanted);
/**
 * @brief Removes the nodes and their descendants as one undo entry and clears
 * the selection.
 * @param document Document to edit.
 * @param nodes Nodes to remove.
 * @param name Undo menu label.
 */
void remove_nodes(class Document& document, std::span<const Guid> nodes,
                  std::string name);
/**
 * @brief Groups sibling nodes under a new Group entity as one undo entry and
 * selects it.
 * @param document Document to edit.
 * @param nodes Nodes to group; they must share a parent.
 * @return The new group, or an invalid Guid when the nodes have different
 * parents or none are valid.
 */
[[nodiscard]] Guid create_empty_parent(class Document& document,
                                       std::span<const Guid> nodes);
/**
 * @brief Reparents and reorders nodes as one undo entry, skipping moves into
 * their own subtree.
 * @param document Document to edit.
 * @param nodes Nodes to move.
 * @param parent New parent, or an invalid Guid for the root.
 * @param index Sibling index to insert at.
 */
void move_nodes(class Document& document, std::span<const Guid> nodes,
                Guid parent, std::size_t index);
/**
 * @brief Sets the active flag of nodes as one undo entry, when anything
 * changes.
 * @param document Document to edit.
 * @param nodes Nodes to change.
 * @param active New flag.
 */
void set_nodes_active(class Document& document, std::span<const Guid> nodes,
                      bool active);
/**
 * @brief Copies a document's nodes under a parent as one undo entry.
 * @param document Document to edit.
 * @param source Content to insert.
 * @param parent Parent node; unknown parents fall back to the root.
 * @param name Undo menu label.
 * @return The new root nodes.
 */
[[nodiscard]] std::vector<Guid> insert_nodes(class Document& document,
                                             const EntityDocument& source,
                                             Guid parent, const char* name);
/**
 * @brief Enables or disables one component as one undo entry.
 * @param document Document to edit.
 * @param target Component to change.
 * @param enabled New state.
 */
void set_component_enabled(class Document& document,
                           const ComponentTarget& target, bool enabled);
/**
 * @brief Resets one component's values to its type defaults, keeping its
 * identity and enabled state.
 * @param document Document to edit.
 * @param registry Registry providing the defaults.
 * @param target Component to reset.
 */
void reset_component(class Document& document,
                     const ComponentRegistry& registry,
                     const ComponentTarget& target);
/**
 * @brief Moves one component within its entity's list.
 * @param document Document to edit.
 * @param target Component to move.
 * @param delta Positions to move by; negative moves earlier. The result is
 * clamped to the list.
 */
void move_component(class Document& document, const ComponentTarget& target,
                    std::ptrdiff_t delta);
/**
 * @brief Overwrites one component's properties and enabled state with those of
 * another of the same type.
 * @param document Document to edit.
 * @param target Component to overwrite.
 * @param source Component to copy from.
 * @param error Receives the failure description when the types differ.
 * @return False when the entity is missing or the types differ.
 */
[[nodiscard]] bool paste_component_values(class Document& document,
                                          const ComponentTarget& target,
                                          const ComponentRecord& source,
                                          std::string& error);

/**
 * @brief Places an asset from the project in the document as one undo entry and
 * selects it: a prefab or interface becomes an instance, other assets become an
 * entity.
 * @param document Document to edit.
 * @param registry Component registry.
 * @param assets Asset library resolving the asset's identity.
 * @param relative Asset path relative to the asset root.
 * @param parent Parent node; unknown parents fall back to the root.
 * @param error Receives the failure description.
 * @return The new node, or an invalid Guid on failure.
 */
[[nodiscard]] Guid instantiate_asset(class Document& document,
                                     const ComponentRegistry& registry,
                                     const AssetLibrary& assets,
                                     const std::string& relative, Guid parent,
                                     std::string& error);

} // namespace voxel::authoring
