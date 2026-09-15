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

struct ComponentRecord {
    Guid id{};
    std::string type;
    std::uint32_t schema_version{1};
    bool enabled{true};
    std::vector<PropertyEntry> properties;

    [[nodiscard]] const PropertyValue*
    find(std::string_view key) const noexcept;
    void set(std::string_view key, PropertyValue value);

    [[nodiscard]] bool
    operator==(const ComponentRecord&) const noexcept = default;
};

struct EntityRecord {
    Guid id{};
    std::string name;
    Transform transform{};
    Guid parent{};
    std::int32_t order{};
    bool active{true};
    std::vector<std::string> groups;
    std::vector<ComponentRecord> components;

    [[nodiscard]] const ComponentRecord*
    find_component(std::string_view type) const noexcept;
    [[nodiscard]] const ComponentRecord*
    find_component(Guid component) const noexcept;

    [[nodiscard]] bool operator==(const EntityRecord&) const noexcept = default;
};

struct PropertyOverride {
    Guid entity{};
    Guid component{};
    std::string property;
    PropertyValue value{};

    [[nodiscard]] bool
    operator==(const PropertyOverride&) const noexcept = default;
};

struct PrefabInstanceRecord {
    Guid id{};
    std::string name;
    Transform transform{};
    Guid parent{};
    std::int32_t order{};
    bool active{true};
    AssetReference prefab{};
    std::vector<PropertyOverride> overrides;

    [[nodiscard]] bool
    operator==(const PrefabInstanceRecord&) const noexcept = default;
};

struct EntityDocument {
    std::vector<EntityRecord> entities;
    std::vector<PrefabInstanceRecord> instances;

    [[nodiscard]] bool empty() const noexcept {
        return entities.empty() && instances.empty();
    }
    [[nodiscard]] bool
    operator==(const EntityDocument&) const noexcept = default;
};

enum class NodeKind : std::uint8_t { Entity, Instance };

struct NodeRef {
    NodeKind kind{NodeKind::Entity};
    Guid id{};

    [[nodiscard]] bool valid() const noexcept {
        return id.valid();
    }
    [[nodiscard]] bool operator==(const NodeRef&) const noexcept = default;
};

[[nodiscard]] const EntityRecord* find_entity(const EntityDocument& document,
                                              Guid id) noexcept;
[[nodiscard]] EntityRecord* find_entity(EntityDocument& document,
                                        Guid id) noexcept;
[[nodiscard]] const PrefabInstanceRecord*
find_instance(const EntityDocument& document, Guid id) noexcept;
[[nodiscard]] PrefabInstanceRecord* find_instance(EntityDocument& document,
                                                  Guid id) noexcept;
[[nodiscard]] NodeRef find_node(const EntityDocument& document,
                                Guid id) noexcept;
[[nodiscard]] bool has_node(const EntityDocument& document, Guid id) noexcept;
[[nodiscard]] std::vector<NodeRef> node_order(const EntityDocument& document);
[[nodiscard]] std::vector<NodeRef> child_nodes(const EntityDocument& document,
                                               Guid parent);
[[nodiscard]] std::vector<NodeRef> subtree_nodes(const EntityDocument& document,
                                                 Guid root);
[[nodiscard]] Guid node_parent(const EntityDocument& document,
                               Guid id) noexcept;
[[nodiscard]] std::string_view node_name(const EntityDocument& document,
                                         Guid id) noexcept;
[[nodiscard]] Transform node_transform(const EntityDocument& document,
                                       Guid id) noexcept;
[[nodiscard]] Transform node_global_transform(const EntityDocument& document,
                                              Guid id) noexcept;
[[nodiscard]] bool node_active(const EntityDocument& document,
                               Guid id) noexcept;
[[nodiscard]] bool is_ancestor(const EntityDocument& document, Guid ancestor,
                               Guid node) noexcept;
[[nodiscard]] std::int32_t node_depth(const EntityDocument& document,
                                      Guid node) noexcept;

void set_node_name(EntityDocument& document, Guid id, std::string name);
void set_node_transform(EntityDocument& document, Guid id,
                        const Transform& transform);
void set_node_active(EntityDocument& document, Guid id, bool active);
void set_node_parent(EntityDocument& document, Guid id, Guid parent,
                     bool keep_global);

[[nodiscard]] std::size_t sibling_count(const EntityDocument& document,
                                        Guid parent);
[[nodiscard]] std::size_t node_sibling_index(const EntityDocument& document,
                                             Guid id);
[[nodiscard]] std::int32_t next_sibling_order(const EntityDocument& document,
                                              Guid parent) noexcept;
void set_node_sibling_index(EntityDocument& document, Guid id,
                            std::size_t index);
void move_node(EntityDocument& document, Guid id, Guid parent,
               std::size_t index, bool keep_global);

[[nodiscard]] std::string unique_node_name(const EntityDocument& document,
                                           std::string_view wanted);

[[nodiscard]] std::vector<Guid> selection_roots(const EntityDocument& document,
                                                std::span<const Guid> nodes);
[[nodiscard]] EntityDocument removed_nodes(const EntityDocument& document,
                                           std::span<const Guid> nodes);
[[nodiscard]] EntityDocument extracted_nodes(const EntityDocument& document,
                                             std::span<const Guid> nodes);
[[nodiscard]] std::vector<Guid> inserted_document(EntityDocument& document,
                                                  const EntityDocument& source,
                                                  Guid parent);

[[nodiscard]] const PropertyOverride*
find_override(const PrefabInstanceRecord& instance, Guid entity, Guid component,
              std::string_view property) noexcept;
[[nodiscard]] EntityRecord
effective_entity(const EntityRecord& source,
                 const PrefabInstanceRecord* instance);
[[nodiscard]] EntityDocument
effective_document(const EntityDocument& source,
                   const PrefabInstanceRecord& instance);

[[nodiscard]] EntityRecord make_entity(std::string name);
[[nodiscard]] ComponentRecord
make_component(const ComponentTypeDescriptor& type);

[[nodiscard]] bool property_bool(const ComponentRecord& record,
                                 std::string_view key, bool fallback = false);
[[nodiscard]] std::int64_t property_int(const ComponentRecord& record,
                                        std::string_view key,
                                        std::int64_t fallback = 0);
[[nodiscard]] float property_float(const ComponentRecord& record,
                                   std::string_view key, float fallback = 0.0F);
[[nodiscard]] std::string property_string(const ComponentRecord& record,
                                          std::string_view key,
                                          std::string fallback = {});
[[nodiscard]] Vec3 property_vec3(const ComponentRecord& record,
                                 std::string_view key, Vec3 fallback = {});
[[nodiscard]] Color property_color(const ComponentRecord& record,
                                   std::string_view key, Color fallback = {});
[[nodiscard]] AssetReference property_asset(const ComponentRecord& record,
                                            std::string_view key);
[[nodiscard]] EntityReference property_entity(const ComponentRecord& record,
                                              std::string_view key);

[[nodiscard]] std::vector<std::string>
missing_requirements(const EntityRecord& entity,
                     const ComponentTypeDescriptor& type,
                     const ComponentRegistry& registry);
[[nodiscard]] std::vector<std::string>
component_dependents(const EntityRecord& entity, std::string_view type,
                     const ComponentRegistry& registry);
[[nodiscard]] bool can_add_component(const EntityRecord& entity,
                                     const ComponentTypeDescriptor& type,
                                     std::string& reason);

enum class DiagnosticSeverity : std::uint8_t { Warning, Error };

struct DocumentDiagnostic {
    DiagnosticSeverity severity{DiagnosticSeverity::Error};
    std::string message;
    Guid entity{};
    Guid component{};
};

[[nodiscard]] std::vector<DocumentDiagnostic>
validate_document(const EntityDocument& document,
                  const ComponentRegistry& registry);
[[nodiscard]] bool has_errors(std::span<const DocumentDiagnostic> diagnostics);

} // namespace voxel
