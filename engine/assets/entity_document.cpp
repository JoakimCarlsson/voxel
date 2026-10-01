#include <algorithm>
#include <cstddef>
#include <iterator>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <voxel/entity_document.hpp>

namespace voxel {
namespace {

constexpr std::int32_t max_depth = 4096;

/** Maps each original identifier to its freshly generated replacement. */
using GuidMap = std::unordered_map<Guid, Guid, GuidHash>;

/**
 * @brief Rewrites entity and component references in a property value through
 * an identifier mapping.
 * @param value Value edited in place; arrays are visited recursively.
 * @param mapping Original-to-new identifiers; identifiers absent from it are
 * left unchanged.
 */
void remap_value(PropertyValue& value, const GuidMap& mapping) {
    if (value.type == PropertyType::Array) {
        for (PropertyValue& item : value.items) {
            remap_value(item, mapping);
        }
        return;
    }
    if (value.type != PropertyType::EntityRef &&
        value.type != PropertyType::ComponentRef) {
        return;
    }
    for (Guid& instance : value.entity.instances) {
        const auto found = mapping.find(instance);
        if (found != mapping.end()) {
            instance = found->second;
        }
    }
    const auto entity = mapping.find(value.entity.entity);
    if (entity != mapping.end()) {
        value.entity.entity = entity->second;
    }
    if (value.type == PropertyType::ComponentRef) {
        const auto component = mapping.find(value.component);
        if (component != mapping.end()) {
            value.component = component->second;
        }
    }
}

/**
 * @brief Generates a new identifier for every entity, component and prefab
 * instance of a document.
 * @param document Source document.
 * @param mapping Receives original-to-new identifier pairs; existing entries
 * are kept.
 */
void collect_ids(const EntityDocument& document, GuidMap& mapping) {
    for (const EntityRecord& entity : document.entities) {
        mapping.emplace(entity.id, generate_guid());
        for (const ComponentRecord& component : entity.components) {
            mapping.emplace(component.id, generate_guid());
        }
    }
    for (const PrefabInstanceRecord& instance : document.instances) {
        mapping.emplace(instance.id, generate_guid());
    }
}

/**
 * @brief Looks up the replacement for an identifier.
 * @param mapping Original-to-new identifiers.
 * @param id Identifier to translate.
 * @return The replacement, or id itself when it is unmapped.
 */
[[nodiscard]] Guid mapped(const GuidMap& mapping, Guid id) {
    const auto found = mapping.find(id);
    return found == mapping.end() ? id : found->second;
}

/** A child node paired with its sibling order, used for sorting. */
struct OrderedNode {
    std::int32_t order{};
    NodeRef node{};
};

/**
 * @brief Appends the children of a parent in sibling order.
 * @param document Document to read.
 * @param parent Parent identifier; an invalid Guid selects the roots.
 * @param out Receives the entity and instance children, stably sorted by order.
 */
void append_children(const EntityDocument& document, Guid parent,
                     std::vector<NodeRef>& out) {
    std::vector<OrderedNode> children;
    for (const EntityRecord& entity : document.entities) {
        if (entity.parent == parent) {
            children.push_back(OrderedNode{
                entity.order, NodeRef{NodeKind::Entity, entity.id}});
        }
    }
    for (const PrefabInstanceRecord& instance : document.instances) {
        if (instance.parent == parent) {
            children.push_back(OrderedNode{
                instance.order, NodeRef{NodeKind::Instance, instance.id}});
        }
    }
    std::ranges::stable_sort(children, {}, &OrderedNode::order);
    for (const OrderedNode& child : children) {
        out.push_back(child.node);
    }
}

/**
 * @brief Finds the sibling order slot of a node.
 * @param document Document to search.
 * @param id Entity or prefab instance identifier.
 * @return Pointer to the node's order, or null when the node does not exist.
 */
[[nodiscard]] std::int32_t* order_of(EntityDocument& document,
                                     Guid id) noexcept {
    if (EntityRecord* entity = find_entity(document, id)) {
        return &entity->order;
    }
    if (PrefabInstanceRecord* instance = find_instance(document, id)) {
        return &instance->order;
    }
    return nullptr;
}

/**
 * @brief Appends the descendants of a parent in depth-first order.
 * @param document Document to read.
 * @param parent Parent identifier; an invalid Guid selects the roots.
 * @param out Receives the descendants, each before its own children.
 * @param depth Current depth; recursion stops beyond the maximum depth.
 */
void visit_depth_first(const EntityDocument& document, Guid parent,
                       std::vector<NodeRef>& out, std::int32_t depth) {
    if (depth > max_depth) {
        return;
    }
    std::vector<NodeRef> children;
    append_children(document, parent, children);
    for (const NodeRef& child : children) {
        out.push_back(child);
        visit_depth_first(document, child.id, out, depth + 1);
    }
}

/**
 * @brief Tests whether an identifier is in a list.
 * @param values Identifiers to search.
 * @param id Identifier to find.
 * @return True when id is present.
 */
[[nodiscard]] bool contains(std::span<const Guid> values, Guid id) noexcept {
    return std::ranges::find(values, id) != values.end();
}

} // namespace

const PropertyValue*
ComponentRecord::find(std::string_view key) const noexcept {
    for (const PropertyEntry& entry : properties) {
        if (entry.key == key) {
            return &entry.value;
        }
    }
    return nullptr;
}

void ComponentRecord::set(std::string_view key, PropertyValue value) {
    for (PropertyEntry& entry : properties) {
        if (entry.key == key) {
            entry.value = std::move(value);
            return;
        }
    }
    properties.push_back(PropertyEntry{std::string{key}, std::move(value)});
}

const ComponentRecord*
EntityRecord::find_component(std::string_view type) const noexcept {
    for (const ComponentRecord& component : components) {
        if (component.type == type) {
            return &component;
        }
    }
    return nullptr;
}

const EntityRecord* find_entity(const EntityDocument& document,
                                Guid id) noexcept {
    for (const EntityRecord& entity : document.entities) {
        if (entity.id == id) {
            return &entity;
        }
    }
    return nullptr;
}

EntityRecord* find_entity(EntityDocument& document, Guid id) noexcept {
    for (EntityRecord& entity : document.entities) {
        if (entity.id == id) {
            return &entity;
        }
    }
    return nullptr;
}

const PrefabInstanceRecord* find_instance(const EntityDocument& document,
                                          Guid id) noexcept {
    for (const PrefabInstanceRecord& instance : document.instances) {
        if (instance.id == id) {
            return &instance;
        }
    }
    return nullptr;
}

PrefabInstanceRecord* find_instance(EntityDocument& document,
                                    Guid id) noexcept {
    for (PrefabInstanceRecord& instance : document.instances) {
        if (instance.id == id) {
            return &instance;
        }
    }
    return nullptr;
}

const ComponentRecord*
EntityRecord::find_component(Guid component) const noexcept {
    for (const ComponentRecord& value : components) {
        if (value.id == component) {
            return &value;
        }
    }
    return nullptr;
}

NodeRef find_node(const EntityDocument& document, Guid id) noexcept {
    if (find_entity(document, id) != nullptr) {
        return NodeRef{NodeKind::Entity, id};
    }
    if (find_instance(document, id) != nullptr) {
        return NodeRef{NodeKind::Instance, id};
    }
    return NodeRef{};
}

bool has_node(const EntityDocument& document, Guid id) noexcept {
    return find_node(document, id).valid();
}

std::vector<NodeRef> node_order(const EntityDocument& document) {
    std::vector<NodeRef> order;
    order.reserve(document.entities.size() + document.instances.size());
    visit_depth_first(document, Guid{}, order, 0);
    return order;
}

std::vector<NodeRef> child_nodes(const EntityDocument& document, Guid parent) {
    std::vector<NodeRef> children;
    append_children(document, parent, children);
    return children;
}

std::vector<NodeRef> subtree_nodes(const EntityDocument& document, Guid root) {
    std::vector<NodeRef> result;
    const NodeRef node = find_node(document, root);
    if (!node.valid()) {
        return result;
    }
    result.push_back(node);
    visit_depth_first(document, root, result, 0);
    return result;
}

Guid node_parent(const EntityDocument& document, Guid id) noexcept {
    if (const EntityRecord* entity = find_entity(document, id)) {
        return entity->parent;
    }
    if (const PrefabInstanceRecord* instance = find_instance(document, id)) {
        return instance->parent;
    }
    return Guid{};
}

std::string_view node_name(const EntityDocument& document, Guid id) noexcept {
    if (const EntityRecord* entity = find_entity(document, id)) {
        return entity->name;
    }
    if (const PrefabInstanceRecord* instance = find_instance(document, id)) {
        return instance->name;
    }
    return {};
}

Transform node_transform(const EntityDocument& document, Guid id) noexcept {
    if (const EntityRecord* entity = find_entity(document, id)) {
        return entity->transform;
    }
    if (const PrefabInstanceRecord* instance = find_instance(document, id)) {
        return instance->transform;
    }
    return {};
}

Transform node_global_transform(const EntityDocument& document,
                                Guid id) noexcept {
    if (!has_node(document, id)) {
        return {};
    }
    Transform result = node_transform(document, id);
    Guid current = node_parent(document, id);
    for (std::int32_t depth = 0; depth < max_depth && current.valid();
         ++depth) {
        if (!has_node(document, current)) {
            break;
        }
        result = node_transform(document, current) * result;
        current = node_parent(document, current);
    }
    return result;
}

bool node_active(const EntityDocument& document, Guid id) noexcept {
    if (const EntityRecord* entity = find_entity(document, id)) {
        return entity->active;
    }
    if (const PrefabInstanceRecord* instance = find_instance(document, id)) {
        return instance->active;
    }
    return false;
}

bool is_ancestor(const EntityDocument& document, Guid ancestor,
                 Guid node) noexcept {
    if (!ancestor.valid() || ancestor == node) {
        return ancestor == node;
    }
    Guid current = node;
    for (std::int32_t depth = 0; depth < max_depth && current.valid();
         ++depth) {
        if (current == ancestor) {
            return true;
        }
        current = node_parent(document, current);
    }
    return false;
}

std::int32_t node_depth(const EntityDocument& document, Guid node) noexcept {
    std::int32_t depth = 0;
    Guid current = node_parent(document, node);
    while (current.valid() && depth < max_depth) {
        ++depth;
        current = node_parent(document, current);
    }
    return depth;
}

void set_node_name(EntityDocument& document, Guid id, std::string name) {
    if (EntityRecord* entity = find_entity(document, id)) {
        entity->name = std::move(name);
        return;
    }
    if (PrefabInstanceRecord* instance = find_instance(document, id)) {
        instance->name = std::move(name);
    }
}

void set_node_transform(EntityDocument& document, Guid id,
                        const Transform& transform) {
    if (EntityRecord* entity = find_entity(document, id)) {
        entity->transform = transform;
        return;
    }
    if (PrefabInstanceRecord* instance = find_instance(document, id)) {
        instance->transform = transform;
    }
}

void set_node_active(EntityDocument& document, Guid id, bool active) {
    if (EntityRecord* entity = find_entity(document, id)) {
        entity->active = active;
        return;
    }
    if (PrefabInstanceRecord* instance = find_instance(document, id)) {
        instance->active = active;
    }
}

void set_node_parent(EntityDocument& document, Guid id, Guid parent,
                     bool keep_global) {
    if (id == parent || !has_node(document, id)) {
        return;
    }
    if (parent.valid() && !has_node(document, parent)) {
        return;
    }
    if (parent.valid() && is_ancestor(document, id, parent)) {
        return;
    }
    if (node_parent(document, id) == parent) {
        return;
    }
    const Transform global = node_global_transform(document, id);
    const std::int32_t order = next_sibling_order(document, parent);
    if (EntityRecord* entity = find_entity(document, id)) {
        entity->parent = parent;
        entity->order = order;
    } else if (PrefabInstanceRecord* instance = find_instance(document, id)) {
        instance->parent = parent;
        instance->order = order;
    }
    if (!keep_global) {
        return;
    }
    const Transform parent_global =
        parent.valid() ? node_global_transform(document, parent) : Transform{};
    set_node_transform(document, id,
                       inverse_orthonormal(parent_global) * global);
}

std::size_t sibling_count(const EntityDocument& document, Guid parent) {
    return child_nodes(document, parent).size();
}

std::size_t node_sibling_index(const EntityDocument& document, Guid id) {
    const std::vector<NodeRef> siblings =
        child_nodes(document, node_parent(document, id));
    const auto found = std::ranges::find(siblings, id, &NodeRef::id);
    return found == siblings.end()
               ? siblings.size()
               : static_cast<std::size_t>(found - siblings.begin());
}

std::int32_t next_sibling_order(const EntityDocument& document,
                                Guid parent) noexcept {
    std::int32_t next = 0;
    for (const EntityRecord& entity : document.entities) {
        if (entity.parent == parent && entity.order >= next) {
            next = entity.order + 1;
        }
    }
    for (const PrefabInstanceRecord& instance : document.instances) {
        if (instance.parent == parent && instance.order >= next) {
            next = instance.order + 1;
        }
    }
    return next;
}

void set_node_sibling_index(EntityDocument& document, Guid id,
                            std::size_t index) {
    if (!has_node(document, id)) {
        return;
    }
    std::vector<NodeRef> siblings =
        child_nodes(document, node_parent(document, id));
    const auto found = std::ranges::find(siblings, id, &NodeRef::id);
    if (found == siblings.end()) {
        return;
    }
    const NodeRef moved = *found;
    siblings.erase(found);
    siblings.insert(siblings.begin() + static_cast<std::ptrdiff_t>(
                                           std::min(index, siblings.size())),
                    moved);
    std::int32_t order = 0;
    for (const NodeRef& sibling : siblings) {
        if (std::int32_t* slot = order_of(document, sibling.id)) {
            *slot = order;
        }
        ++order;
    }
}

void move_node(EntityDocument& document, Guid id, Guid parent,
               std::size_t index, bool keep_global) {
    if (!has_node(document, id) || id == parent) {
        return;
    }
    if (parent.valid() &&
        (!has_node(document, parent) || is_ancestor(document, id, parent))) {
        return;
    }
    if (node_parent(document, id) != parent) {
        set_node_parent(document, id, parent, keep_global);
    }
    set_node_sibling_index(document, id, index);
}

std::string unique_node_name(const EntityDocument& document,
                             std::string_view wanted) {
    const auto taken = [&document](std::string_view name) {
        const auto same = [name](const auto& record) {
            return record.name == name;
        };
        return std::ranges::any_of(document.entities, same) ||
               std::ranges::any_of(document.instances, same);
    };
    std::string base{wanted.empty() ? std::string_view{"Entity"} : wanted};
    if (!taken(base)) {
        return base;
    }
    for (int suffix = 2; suffix < 10000; ++suffix) {
        std::string candidate = base + " " + std::to_string(suffix);
        if (!taken(candidate)) {
            return candidate;
        }
    }
    return base;
}

std::vector<Guid> selection_roots(const EntityDocument& document,
                                  std::span<const Guid> nodes) {
    std::vector<Guid> roots;
    for (const NodeRef& node : node_order(document)) {
        if (!contains(nodes, node.id)) {
            continue;
        }
        const bool nested =
            std::ranges::any_of(roots, [&document, &node](Guid root) {
                return is_ancestor(document, root, node.id);
            });
        if (!nested) {
            roots.push_back(node.id);
        }
    }
    return roots;
}

EntityDocument removed_nodes(const EntityDocument& document,
                             std::span<const Guid> nodes) {
    std::vector<Guid> removed;
    for (const Guid root : selection_roots(document, nodes)) {
        for (const NodeRef& node : subtree_nodes(document, root)) {
            removed.push_back(node.id);
        }
    }
    if (removed.empty()) {
        return document;
    }
    EntityDocument result;
    for (const EntityRecord& entity : document.entities) {
        if (!contains(removed, entity.id)) {
            result.entities.push_back(entity);
        }
    }
    for (const PrefabInstanceRecord& instance : document.instances) {
        if (!contains(removed, instance.id)) {
            result.instances.push_back(instance);
        }
    }
    return result;
}

EntityDocument extracted_nodes(const EntityDocument& document,
                               std::span<const Guid> nodes) {
    EntityDocument fragment;
    const std::vector<Guid> roots = selection_roots(document, nodes);
    for (const Guid root : roots) {
        for (const NodeRef& node : subtree_nodes(document, root)) {
            if (node.kind == NodeKind::Entity) {
                EntityRecord copy = *find_entity(document, node.id);
                if (node.id == root) {
                    copy.parent = Guid{};
                }
                fragment.entities.push_back(std::move(copy));
                continue;
            }
            PrefabInstanceRecord copy = *find_instance(document, node.id);
            if (node.id == root) {
                copy.parent = Guid{};
            }
            fragment.instances.push_back(std::move(copy));
        }
    }
    return fragment;
}

std::vector<Guid> inserted_document(EntityDocument& document,
                                    const EntityDocument& source, Guid parent) {
    GuidMap mapping;
    collect_ids(source, mapping);
    std::vector<Guid> roots;
    std::int32_t order = next_sibling_order(document, parent);

    for (const EntityRecord& entity : source.entities) {
        EntityRecord copy = entity;
        copy.id = mapped(mapping, entity.id);
        copy.parent =
            entity.parent.valid() ? mapped(mapping, entity.parent) : parent;
        if (!entity.parent.valid()) {
            copy.name = unique_node_name(document, copy.name);
            copy.order = order++;
            roots.push_back(copy.id);
        }
        for (ComponentRecord& component : copy.components) {
            component.id = mapped(mapping, component.id);
            for (PropertyEntry& property : component.properties) {
                remap_value(property.value, mapping);
            }
        }
        document.entities.push_back(std::move(copy));
    }
    for (const PrefabInstanceRecord& instance : source.instances) {
        PrefabInstanceRecord copy = instance;
        copy.id = mapped(mapping, instance.id);
        copy.parent =
            instance.parent.valid() ? mapped(mapping, instance.parent) : parent;
        if (!instance.parent.valid()) {
            copy.name = unique_node_name(document, copy.name);
            copy.order = order++;
            roots.push_back(copy.id);
        }
        document.instances.push_back(std::move(copy));
    }
    return roots;
}

const PropertyOverride* find_override(const PrefabInstanceRecord& instance,
                                      Guid entity, Guid component,
                                      std::string_view property) noexcept {
    for (const PropertyOverride& value : instance.overrides) {
        if (value.entity == entity && value.component == component &&
            value.property == property) {
            return &value;
        }
    }
    return nullptr;
}

EntityRecord effective_entity(const EntityRecord& source,
                              const PrefabInstanceRecord* instance) {
    EntityRecord result = source;
    if (instance == nullptr) {
        return result;
    }
    if (const PropertyOverride* value =
            find_override(*instance, source.id, Guid{}, "name")) {
        result.name = value->value.text;
    }
    if (const PropertyOverride* value =
            find_override(*instance, source.id, Guid{}, "transform")) {
        result.transform = value->value.transform;
    }
    if (const PropertyOverride* value =
            find_override(*instance, source.id, Guid{}, "active")) {
        result.active = value->value.boolean;
    }
    for (ComponentRecord& component : result.components) {
        for (PropertyEntry& entry : component.properties) {
            const PropertyOverride* value =
                find_override(*instance, source.id, component.id, entry.key);
            if (value != nullptr && value->value.type == entry.value.type) {
                entry.value = value->value;
            }
        }
    }
    return result;
}

EntityDocument effective_document(const EntityDocument& source,
                                  const PrefabInstanceRecord& instance) {
    EntityDocument result;
    result.instances = source.instances;
    result.entities.reserve(source.entities.size());
    for (const EntityRecord& entity : source.entities) {
        result.entities.push_back(effective_entity(entity, &instance));
    }
    return result;
}

EntityRecord make_entity(std::string name) {
    EntityRecord record{};
    record.id = generate_guid();
    record.name = std::move(name);
    return record;
}

ComponentRecord make_component(const ComponentTypeDescriptor& type) {
    ComponentRecord record{};
    record.id = generate_guid();
    record.type = type.key;
    record.schema_version = type.schema_version;
    for (const PropertyDescriptor& property : type.properties) {
        record.properties.push_back(
            PropertyEntry{property.key, property.default_value});
    }
    return record;
}

bool property_bool(const ComponentRecord& record, std::string_view key,
                   bool fallback) {
    const PropertyValue* value = record.find(key);
    return value != nullptr && value->type == PropertyType::Bool
               ? value->boolean
               : fallback;
}

std::int64_t property_int(const ComponentRecord& record, std::string_view key,
                          std::int64_t fallback) {
    const PropertyValue* value = record.find(key);
    return value != nullptr && value->type == PropertyType::Int ? value->integer
                                                                : fallback;
}

float property_float(const ComponentRecord& record, std::string_view key,
                     float fallback) {
    const PropertyValue* value = record.find(key);
    return value != nullptr && value->type == PropertyType::Float
               ? value->number
               : fallback;
}

std::string property_string(const ComponentRecord& record, std::string_view key,
                            std::string fallback) {
    const PropertyValue* value = record.find(key);
    if (value == nullptr || (value->type != PropertyType::String &&
                             value->type != PropertyType::Enum)) {
        return fallback;
    }
    return value->text;
}

Vec3 property_vec3(const ComponentRecord& record, std::string_view key,
                   Vec3 fallback) {
    const PropertyValue* value = record.find(key);
    return value != nullptr && value->type == PropertyType::Vec3 ? value->vector
                                                                 : fallback;
}

Color property_color(const ComponentRecord& record, std::string_view key,
                     Color fallback) {
    const PropertyValue* value = record.find(key);
    return value != nullptr && value->type == PropertyType::Color ? value->color
                                                                  : fallback;
}

AssetReference property_asset(const ComponentRecord& record,
                              std::string_view key) {
    const PropertyValue* value = record.find(key);
    if (value == nullptr || value->type != PropertyType::AssetRef) {
        return {};
    }
    return value->asset;
}

EntityReference property_entity(const ComponentRecord& record,
                                std::string_view key) {
    const PropertyValue* value = record.find(key);
    if (value == nullptr || (value->type != PropertyType::EntityRef &&
                             value->type != PropertyType::ComponentRef)) {
        return {};
    }
    return value->entity;
}

std::vector<std::string>
missing_requirements(const EntityRecord& entity,
                     const ComponentTypeDescriptor& type,
                     const ComponentRegistry& registry) {
    std::vector<std::string> missing;
    for (const std::string& required : type.required_types) {
        if (entity.find_component(required) != nullptr) {
            continue;
        }
        if (std::ranges::find(missing, required) == missing.end()) {
            missing.push_back(required);
        }
        const ComponentTypeDescriptor* nested = registry.find(required);
        if (nested == nullptr) {
            continue;
        }
        for (const std::string& deeper :
             missing_requirements(entity, *nested, registry)) {
            if (std::ranges::find(missing, deeper) == missing.end()) {
                missing.push_back(deeper);
            }
        }
    }
    return missing;
}

std::vector<std::string>
component_dependents(const EntityRecord& entity, std::string_view type,
                     const ComponentRegistry& registry) {
    std::vector<std::string> dependents;
    for (const ComponentRecord& component : entity.components) {
        const ComponentTypeDescriptor* descriptor =
            registry.find(component.type);
        if (descriptor == nullptr) {
            continue;
        }
        if (std::ranges::find(descriptor->required_types, type) !=
            descriptor->required_types.end()) {
            dependents.push_back(component.type);
        }
    }
    return dependents;
}

bool can_add_component(const EntityRecord& entity,
                       const ComponentTypeDescriptor& type,
                       std::string& reason) {
    if (!type.allow_multiple && entity.find_component(type.key) != nullptr) {
        reason = type.label + " is already on this entity";
        return false;
    }
    for (const std::string& conflict : type.conflicting_types) {
        if (entity.find_component(conflict) != nullptr) {
            reason = type.label + " cannot be combined with " + conflict;
            return false;
        }
    }
    for (const ComponentRecord& component : entity.components) {
        if (std::ranges::find(type.conflicting_types, component.type) !=
            type.conflicting_types.end()) {
            reason = type.label + " cannot be combined with " + component.type;
            return false;
        }
    }
    reason.clear();
    return true;
}

namespace {

/**
 * @brief Checks one component against its registered type.
 * @param entity Entity owning the component.
 * @param component Component to check.
 * @param registry Registry of component types.
 * @param out Receives diagnostics for an unavailable type, a schema version
 * mismatch, unknown properties, wrongly typed values, and missing required or
 * present conflicting components.
 */
void validate_component(const EntityRecord& entity,
                        const ComponentRecord& component,
                        const ComponentRegistry& registry,
                        std::vector<DocumentDiagnostic>& out) {
    const ComponentTypeDescriptor* type = registry.find(component.type);
    if (type == nullptr) {
        out.push_back(DocumentDiagnostic{
            DiagnosticSeverity::Warning,
            "component type " + component.type +
                " is unavailable; its data is preserved but inert",
            entity.id, component.id});
        return;
    }
    if (type->schema_version != component.schema_version) {
        out.push_back(DocumentDiagnostic{
            DiagnosticSeverity::Error,
            "component " + component.type + " has schema version " +
                std::to_string(component.schema_version) + " but " +
                std::to_string(type->schema_version) + " is required",
            entity.id, component.id});
    }
    for (const PropertyEntry& entry : component.properties) {
        const PropertyDescriptor* property = type->find_property(entry.key);
        if (property == nullptr) {
            out.push_back(DocumentDiagnostic{
                DiagnosticSeverity::Warning,
                "property " + entry.key + " is not part of " + component.type,
                entity.id, component.id});
            continue;
        }
        if (property->type != entry.value.type) {
            out.push_back(DocumentDiagnostic{DiagnosticSeverity::Error,
                                             "property " + entry.key + " of " +
                                                 component.type +
                                                 " has the wrong value type",
                                             entity.id, component.id});
        }
    }
    for (const std::string& required : type->required_types) {
        if (entity.find_component(required) == nullptr) {
            out.push_back(DocumentDiagnostic{DiagnosticSeverity::Error,
                                             component.type + " requires " +
                                                 required +
                                                 " on the same entity",
                                             entity.id, component.id});
        }
    }
    for (const std::string& conflict : type->conflicting_types) {
        if (entity.find_component(conflict) != nullptr) {
            out.push_back(DocumentDiagnostic{
                DiagnosticSeverity::Error,
                component.type + " cannot be combined with " + conflict,
                entity.id, component.id});
        }
    }
}

} // namespace

std::vector<DocumentDiagnostic>
validate_document(const EntityDocument& document,
                  const ComponentRegistry& registry) {
    std::vector<DocumentDiagnostic> out;
    std::unordered_set<Guid, GuidHash> seen;

    const auto claim = [&seen, &out](Guid id, const std::string& what,
                                     Guid owner) {
        if (!id.valid()) {
            out.push_back(DocumentDiagnostic{DiagnosticSeverity::Error,
                                             what + " has no identifier", owner,
                                             Guid{}});
            return;
        }
        if (!seen.insert(id).second) {
            out.push_back(DocumentDiagnostic{
                DiagnosticSeverity::Error,
                what + " reuses identifier " + to_string(id), owner, Guid{}});
        }
    };

    for (const EntityRecord& entity : document.entities) {
        claim(entity.id, "entity " + entity.name, entity.id);
        for (const ComponentRecord& component : entity.components) {
            claim(component.id, "component " + component.type, entity.id);
        }
    }
    for (const PrefabInstanceRecord& instance : document.instances) {
        claim(instance.id, "prefab instance " + instance.name, instance.id);
    }

    for (const EntityRecord& entity : document.entities) {
        if (entity.parent.valid() && !has_node(document, entity.parent)) {
            out.push_back(DocumentDiagnostic{DiagnosticSeverity::Error,
                                             "entity " + entity.name +
                                                 " has a missing parent",
                                             entity.id, Guid{}});
        }
        if (node_depth(document, entity.id) >= max_depth) {
            out.push_back(DocumentDiagnostic{DiagnosticSeverity::Error,
                                             "entity " + entity.name +
                                                 " is part of a parent cycle",
                                             entity.id, Guid{}});
        }
        for (const ComponentRecord& component : entity.components) {
            validate_component(entity, component, registry, out);
        }
    }
    for (const PrefabInstanceRecord& instance : document.instances) {
        if (instance.parent.valid() && !has_node(document, instance.parent)) {
            out.push_back(DocumentDiagnostic{
                DiagnosticSeverity::Error,
                "prefab instance " + instance.name + " has a missing parent",
                instance.id, Guid{}});
        }
        if (!instance.prefab.asset.valid()) {
            out.push_back(
                DocumentDiagnostic{DiagnosticSeverity::Error,
                                   "prefab instance " + instance.name +
                                       " does not reference a prefab asset",
                                   instance.id, Guid{}});
        }
    }
    return out;
}

bool has_errors(std::span<const DocumentDiagnostic> diagnostics) {
    return std::ranges::any_of(
        diagnostics, [](const DocumentDiagnostic& diagnostic) {
            return diagnostic.severity == DiagnosticSeverity::Error;
        });
}

} // namespace voxel
