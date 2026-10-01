#pragma once

#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/component_type.hpp>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>
#include <voxel/property.hpp>

namespace voxel {

/** @brief A component of an authored entity. */
struct ComponentRecord {
    Guid id{};
    std::string type;
    std::uint32_t schema_version{1};
    bool enabled{true};
    std::vector<PropertyEntry> properties;

    /**
     * @brief Finds a property value by key.
     * @param key Property key.
     * @return Pointer to the value, or null when absent.
     */
    [[nodiscard]] const PropertyValue*
    find(std::string_view key) const noexcept;
    /**
     * @brief Sets a property value, replacing any existing one.
     * @param key Property key.
     * @param value New value.
     */
    void set(std::string_view key, PropertyValue value);

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const ComponentRecord&) const noexcept = default;
};

/** @brief An authored entity with its components. */
struct EntityRecord {
    Guid id{};
    std::string name;
    Transform transform{};
    Guid parent{};
    std::int32_t order{};
    bool active{true};
    std::vector<std::string> groups;
    std::vector<ComponentRecord> components;

    /**
     * @brief Finds the first component of a type.
     * @param type Component type key.
     * @return Pointer to the record, or null when absent.
     */
    [[nodiscard]] const ComponentRecord*
    find_component(std::string_view type) const noexcept;
    /**
     * @brief Finds a component by identifier.
     * @param component Component identifier.
     * @return Pointer to the record, or null when absent.
     */
    [[nodiscard]] const ComponentRecord*
    find_component(Guid component) const noexcept;

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool operator==(const EntityRecord&) const noexcept = default;
};

/** @brief A property value overridden on a prefab instance. */
struct PropertyOverride {
    Guid entity{};
    Guid component{};
    std::string property;
    PropertyValue value{};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const PropertyOverride&) const noexcept = default;
};

/** @brief An instance of a prefab placed in a document. */
struct PrefabInstanceRecord {
    Guid id{};
    std::string name;
    Transform transform{};
    Guid parent{};
    std::int32_t order{};
    bool active{true};
    AssetReference prefab{};
    std::vector<PropertyOverride> overrides;

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const PrefabInstanceRecord&) const noexcept = default;
};

/** @brief The entities and prefab instances of a scene or prefab. */
struct EntityDocument {
    std::vector<EntityRecord> entities;
    std::vector<PrefabInstanceRecord> instances;

    /**
     * @brief Tells whether the document holds no nodes.
     * @return True when empty.
     */
    [[nodiscard]] bool empty() const noexcept {
        return entities.empty() && instances.empty();
    }
    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const EntityDocument&) const noexcept = default;
};

/** @brief Whether a node is an entity or a prefab instance. */
enum class NodeKind : std::uint8_t { Entity, Instance };

/** @brief A reference to a node of a document. */
struct NodeRef {
    NodeKind kind{NodeKind::Entity};
    Guid id{};

    /**
     * @brief Tells whether the reference names a node.
     * @return True when the identifier is set.
     */
    [[nodiscard]] bool valid() const noexcept {
        return id.valid();
    }
    /**
     * @brief Compares kind and identifier.
     * @return True when equal.
     */
    [[nodiscard]] bool operator==(const NodeRef&) const noexcept = default;
};

/**
 * @brief Finds an entity record.
 * @param document Document to search.
 * @param id Entity identifier.
 * @return Pointer to the record, or null when absent.
 */
[[nodiscard]] const EntityRecord* find_entity(const EntityDocument& document,
                                              Guid id) noexcept;
/**
 * @brief Finds an entity record for modification.
 * @param document Document to search.
 * @param id Entity identifier.
 * @return Pointer to the record, or null when absent.
 */
[[nodiscard]] EntityRecord* find_entity(EntityDocument& document,
                                        Guid id) noexcept;
/**
 * @brief Finds a prefab instance record.
 * @param document Document to search.
 * @param id Instance identifier.
 * @return Pointer to the record, or null when absent.
 */
[[nodiscard]] const PrefabInstanceRecord*
find_instance(const EntityDocument& document, Guid id) noexcept;
/**
 * @brief Finds a prefab instance record for modification.
 * @param document Document to search.
 * @param id Instance identifier.
 * @return Pointer to the record, or null when absent.
 */
[[nodiscard]] PrefabInstanceRecord* find_instance(EntityDocument& document,
                                                  Guid id) noexcept;
/**
 * @brief Finds a node by identifier.
 * @param document Document to search.
 * @param id Node identifier.
 * @return Reference to the node, invalid when absent.
 */
[[nodiscard]] NodeRef find_node(const EntityDocument& document,
                                Guid id) noexcept;
/**
 * @brief Tells whether a node exists.
 * @param document Document to search.
 * @param id Node identifier.
 * @return True when found.
 */
[[nodiscard]] bool has_node(const EntityDocument& document, Guid id) noexcept;
/**
 * @brief Lists every node in hierarchy order.
 * @param document Document to read.
 * @return Nodes, parents before children, siblings by order.
 */
[[nodiscard]] std::vector<NodeRef> node_order(const EntityDocument& document);
/**
 * @brief Lists the direct children of a node.
 * @param document Document to read.
 * @param parent Parent identifier, invalid for roots.
 * @return Children ordered by sibling order.
 */
[[nodiscard]] std::vector<NodeRef> child_nodes(const EntityDocument& document,
                                               Guid parent);
/**
 * @brief Lists a node and all its descendants.
 * @param document Document to read.
 * @param root Subtree root identifier.
 * @return Nodes, the root first.
 */
[[nodiscard]] std::vector<NodeRef> subtree_nodes(const EntityDocument& document,
                                                 Guid root);
/**
 * @brief Returns the parent of a node.
 * @param document Document to read.
 * @param id Node identifier.
 * @return Parent identifier, invalid for roots.
 */
[[nodiscard]] Guid node_parent(const EntityDocument& document,
                               Guid id) noexcept;
/**
 * @brief Returns the name of a node.
 * @param document Document to read.
 * @param id Node identifier.
 * @return Name, empty when absent.
 */
[[nodiscard]] std::string_view node_name(const EntityDocument& document,
                                         Guid id) noexcept;
/**
 * @brief Returns the local transform of a node.
 * @param document Document to read.
 * @param id Node identifier.
 * @return Transform relative to the parent.
 */
[[nodiscard]] Transform node_transform(const EntityDocument& document,
                                       Guid id) noexcept;
/**
 * @brief Returns the world transform of a node.
 * @param document Document to read.
 * @param id Node identifier.
 * @return Transform composed along the ancestors.
 */
[[nodiscard]] Transform node_global_transform(const EntityDocument& document,
                                              Guid id) noexcept;
/**
 * @brief Tells whether a node is active.
 * @param document Document to read.
 * @param id Node identifier.
 * @return True when the node itself is active.
 */
[[nodiscard]] bool node_active(const EntityDocument& document,
                               Guid id) noexcept;
/**
 * @brief Tells whether a node descends from another.
 * @param document Document to read.
 * @param ancestor Candidate ancestor.
 * @param node Node to test.
 * @return True when ancestor is above node.
 */
[[nodiscard]] bool is_ancestor(const EntityDocument& document, Guid ancestor,
                               Guid node) noexcept;
/**
 * @brief Counts the ancestors of a node.
 * @param document Document to read.
 * @param node Node identifier.
 * @return Depth, zero for roots.
 */
[[nodiscard]] std::int32_t node_depth(const EntityDocument& document,
                                      Guid node) noexcept;

/**
 * @brief Renames a node.
 * @param document Document to edit.
 * @param id Node identifier.
 * @param name New name.
 */
void set_node_name(EntityDocument& document, Guid id, std::string name);
/**
 * @brief Sets the local transform of a node.
 * @param document Document to edit.
 * @param id Node identifier.
 * @param transform New local transform.
 */
void set_node_transform(EntityDocument& document, Guid id,
                        const Transform& transform);
/**
 * @brief Sets whether a node is active.
 * @param document Document to edit.
 * @param id Node identifier.
 * @param active New state.
 */
void set_node_active(EntityDocument& document, Guid id, bool active);
/**
 * @brief Reparents a node.
 * @param document Document to edit.
 * @param id Node identifier.
 * @param parent New parent, invalid for root.
 * @param keep_global True to adjust the local transform so the world transform
 * is unchanged.
 */
void set_node_parent(EntityDocument& document, Guid id, Guid parent,
                     bool keep_global);

/**
 * @brief Counts the children of a node.
 * @param document Document to read.
 * @param parent Parent identifier, invalid for roots.
 * @return Child count.
 */
[[nodiscard]] std::size_t sibling_count(const EntityDocument& document,
                                        Guid parent);
/**
 * @brief Returns the position of a node among its siblings.
 * @param document Document to read.
 * @param id Node identifier.
 * @return Zero-based index.
 */
[[nodiscard]] std::size_t node_sibling_index(const EntityDocument& document,
                                             Guid id);
/**
 * @brief Returns a sibling order value that sorts after all current children.
 * @param document Document to read.
 * @param parent Parent identifier.
 * @return Order value.
 */
[[nodiscard]] std::int32_t next_sibling_order(const EntityDocument& document,
                                              Guid parent) noexcept;
/**
 * @brief Moves a node to a position among its siblings.
 * @param document Document to edit.
 * @param id Node identifier.
 * @param index Target index.
 */
void set_node_sibling_index(EntityDocument& document, Guid id,
                            std::size_t index);
/**
 * @brief Reparents a node and places it among its new siblings.
 * @param document Document to edit.
 * @param id Node identifier.
 * @param parent New parent, invalid for root.
 * @param index Target index.
 * @param keep_global True to preserve the world transform.
 */
void move_node(EntityDocument& document, Guid id, Guid parent,
               std::size_t index, bool keep_global);

/**
 * @brief Makes a node name unique among all nodes.
 * @param document Document to read.
 * @param wanted Preferred name.
 * @return The name, with a numeric suffix when taken.
 */
[[nodiscard]] std::string unique_node_name(const EntityDocument& document,
                                           std::string_view wanted);

/**
 * @brief Reduces a selection to nodes whose ancestors are not selected.
 * @param document Document to read.
 * @param nodes Selected identifiers.
 * @return The topmost selected identifiers.
 */
[[nodiscard]] std::vector<Guid> selection_roots(const EntityDocument& document,
                                                std::span<const Guid> nodes);
/**
 * @brief Returns a copy of a document without nodes and their subtrees.
 * @param document Document to read.
 * @param nodes Roots of the subtrees to remove.
 * @return The remaining document.
 */
[[nodiscard]] EntityDocument removed_nodes(const EntityDocument& document,
                                           std::span<const Guid> nodes);
/**
 * @brief Copies nodes and their subtrees into a new document.
 * @param document Document to read.
 * @param nodes Roots of the subtrees to copy.
 * @return The extracted document.
 */
[[nodiscard]] EntityDocument extracted_nodes(const EntityDocument& document,
                                             std::span<const Guid> nodes);
/**
 * @brief Inserts a document's nodes with fresh identifiers.
 * @param document Document to edit.
 * @param source Document to insert.
 * @param parent Parent of the inserted roots.
 * @return Identifiers of the inserted roots.
 */
[[nodiscard]] std::vector<Guid> inserted_document(EntityDocument& document,
                                                  const EntityDocument& source,
                                                  Guid parent);

/**
 * @brief Finds an override of an instance.
 * @param instance Instance to search.
 * @param entity Prefab entity identifier.
 * @param component Prefab component identifier.
 * @param property Property key.
 * @return Pointer to the override, or null when absent.
 */
[[nodiscard]] const PropertyOverride*
find_override(const PrefabInstanceRecord& instance, Guid entity, Guid component,
              std::string_view property) noexcept;
/**
 * @brief Applies an instance's overrides to an entity.
 * @param source Prefab entity.
 * @param instance Instance providing overrides, or null.
 * @return The entity with overridden values.
 */
[[nodiscard]] EntityRecord
effective_entity(const EntityRecord& source,
                 const PrefabInstanceRecord* instance);
/**
 * @brief Expands a prefab instance into its effective entities.
 * @param source Prefab document.
 * @param instance Instance providing overrides.
 * @return The document with overrides applied.
 */
[[nodiscard]] EntityDocument
effective_document(const EntityDocument& source,
                   const PrefabInstanceRecord& instance);

/**
 * @brief Creates an entity with a new identifier.
 * @param name Entity name.
 * @return The entity record.
 */
[[nodiscard]] EntityRecord make_entity(std::string name);
/**
 * @brief Creates a component with defaults from its type.
 * @param type Component type descriptor.
 * @return The component record.
 */
[[nodiscard]] ComponentRecord
make_component(const ComponentTypeDescriptor& type);

/**
 * @brief Reads a boolean property.
 * @param record Component record.
 * @param key Property key.
 * @param fallback Value when missing or mistyped.
 * @return The value.
 */
[[nodiscard]] bool property_bool(const ComponentRecord& record,
                                 std::string_view key, bool fallback = false);
/**
 * @brief Reads an integer property.
 * @param record Component record.
 * @param key Property key.
 * @param fallback Value when missing or mistyped.
 * @return The value.
 */
[[nodiscard]] std::int64_t property_int(const ComponentRecord& record,
                                        std::string_view key,
                                        std::int64_t fallback = 0);
/**
 * @brief Reads a float property.
 * @param record Component record.
 * @param key Property key.
 * @param fallback Value when missing or mistyped.
 * @return The value.
 */
[[nodiscard]] float property_float(const ComponentRecord& record,
                                   std::string_view key, float fallback = 0.0F);
/**
 * @brief Reads a string property.
 * @param record Component record.
 * @param key Property key.
 * @param fallback Value when missing or mistyped.
 * @return The value.
 */
[[nodiscard]] std::string property_string(const ComponentRecord& record,
                                          std::string_view key,
                                          std::string fallback = {});
/**
 * @brief Reads a vector property.
 * @param record Component record.
 * @param key Property key.
 * @param fallback Value when missing or mistyped.
 * @return The value.
 */
[[nodiscard]] Vec3 property_vec3(const ComponentRecord& record,
                                 std::string_view key, Vec3 fallback = {});
/**
 * @brief Reads a color property.
 * @param record Component record.
 * @param key Property key.
 * @param fallback Value when missing or mistyped.
 * @return The value.
 */
[[nodiscard]] Color property_color(const ComponentRecord& record,
                                   std::string_view key, Color fallback = {});
/**
 * @brief Reads an asset reference property.
 * @param record Component record.
 * @param key Property key.
 * @return The reference, empty when missing.
 */
[[nodiscard]] AssetReference property_asset(const ComponentRecord& record,
                                            std::string_view key);
/**
 * @brief Reads an entity reference property.
 * @param record Component record.
 * @param key Property key.
 * @return The reference, empty when missing.
 */
[[nodiscard]] EntityReference property_entity(const ComponentRecord& record,
                                              std::string_view key);

/**
 * @brief Lists the required component types an entity lacks.
 * @param entity Entity to check.
 * @param type Component type to add.
 * @param registry Registry holding dependency rules.
 * @return Missing type keys.
 */
[[nodiscard]] std::vector<std::string>
missing_requirements(const EntityRecord& entity,
                     const ComponentTypeDescriptor& type,
                     const ComponentRegistry& registry);
/**
 * @brief Lists the components that require a type.
 * @param entity Entity to check.
 * @param type Component type key.
 * @param registry Registry holding dependency rules.
 * @return Type keys of the dependents.
 */
[[nodiscard]] std::vector<std::string>
component_dependents(const EntityRecord& entity, std::string_view type,
                     const ComponentRegistry& registry);
/**
 * @brief Tells whether a component type can be added to an entity.
 * @param entity Entity to check.
 * @param type Component type descriptor.
 * @param reason Receives why it cannot.
 * @return True when it can be added.
 */
[[nodiscard]] bool can_add_component(const EntityRecord& entity,
                                     const ComponentTypeDescriptor& type,
                                     std::string& reason);

/** @brief How serious a document diagnostic is. */
enum class DiagnosticSeverity : std::uint8_t { Warning, Error };

/** @brief A problem found in a document. */
struct DocumentDiagnostic {
    DiagnosticSeverity severity{DiagnosticSeverity::Error};
    std::string message;
    Guid entity{};
    Guid component{};
};

/**
 * @brief Checks a document against the registered component schemas.
 * @param document Document to validate.
 * @param registry Registry holding the schemas.
 * @return The diagnostics, empty when valid.
 */
[[nodiscard]] std::vector<DocumentDiagnostic>
validate_document(const EntityDocument& document,
                  const ComponentRegistry& registry);
/**
 * @brief Tells whether any diagnostic is an error.
 * @param diagnostics Diagnostics to inspect.
 * @return True when an error is present.
 */
[[nodiscard]] bool has_errors(std::span<const DocumentDiagnostic> diagnostics);

} // namespace voxel
