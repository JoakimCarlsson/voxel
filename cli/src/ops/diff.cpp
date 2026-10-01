#include "ops/describe.hpp"
#include "ops/ops.hpp"
#include "ops/process.hpp"

#include <algorithm>
#include <exception>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/document_file.hpp>

namespace voxel::cli {
namespace {

/** @brief One row of a diff. */
struct Change {
    std::string change;
    std::string address;
    std::string detail;
    std::string before;
    std::string after;
};

/**
 * @brief Appends a change as a row.
 * @param out The array of rows.
 * @param change The change.
 */
void add_change(Value& out, Change change) {
    Value row = Value::object();
    row.set("change", std::move(change.change));
    row.set("address", std::move(change.address));
    row.set("detail", std::move(change.detail));
    row.set("before", std::move(change.before));
    row.set("after", std::move(change.after));
    out.push(std::move(row));
}

/**
 * @brief Names a property for display, falling back to type.key when it is
 * unregistered.
 * @param registry The component types.
 * @param type The component type key.
 * @param key The property key.
 */
[[nodiscard]] std::string property_label(const ComponentRegistry& registry,
                                         const std::string& type,
                                         const std::string& key) {
    const ComponentTypeDescriptor* found = registry.find(type);
    const PropertyDescriptor* property =
        found == nullptr ? nullptr : found->find_property(key);
    if (property == nullptr) {
        return type + "." + key;
    }
    return found->label + " " + property->label;
}

/**
 * @brief Appends the component additions, removals and property changes of one
 * entity.
 * @param out The array of rows.
 * @param registry The component types.
 * @param address The entity address.
 * @param before The earlier entity.
 * @param after The later entity.
 */
void diff_components(Value& out, const ComponentRegistry& registry,
                     const std::string& address, const EntityRecord& before,
                     const EntityRecord& after) {
    for (const ComponentRecord& old : before.components) {
        const ComponentRecord* now = after.find_component(old.id);
        if (now == nullptr) {
            add_change(out,
                       Change{"component removed", address, old.type, {}, {}});
            continue;
        }
        if (old.enabled != now->enabled) {
            add_change(out, Change{"component enabled", address, old.type,
                                   old.enabled ? "true" : "false",
                                   now->enabled ? "true" : "false"});
        }
        for (const PropertyEntry& entry : old.properties) {
            const PropertyValue* value = now->find(entry.key);
            if (value == nullptr) {
                add_change(out,
                           Change{"property removed",
                                  address,
                                  property_label(registry, old.type, entry.key),
                                  property_text(entry.value),
                                  {}});
                continue;
            }
            if (!(*value == entry.value)) {
                add_change(out,
                           Change{"property", address,
                                  property_label(registry, old.type, entry.key),
                                  property_text(entry.value),
                                  property_text(*value)});
            }
        }
        for (const PropertyEntry& entry : now->properties) {
            if (old.find(entry.key) == nullptr) {
                add_change(
                    out, Change{"property added",
                                address,
                                property_label(registry, now->type, entry.key),
                                {},
                                property_text(entry.value)});
            }
        }
    }
    for (const ComponentRecord& now : after.components) {
        if (before.find_component(now.id) == nullptr) {
            add_change(out,
                       Change{"component added", address, now.type, {}, {}});
        }
    }
}

/** @brief Names an override by its entity and property. */
[[nodiscard]] std::string override_key(const PropertyOverride& value) {
    return to_string(value.entity) + " " + value.property;
}

/**
 * @brief Appends the override additions, removals and changes of one prefab
 * instance.
 * @param out The array of rows.
 * @param address The instance address.
 * @param before The earlier instance.
 * @param after The later instance.
 */
void diff_overrides(Value& out, const std::string& address,
                    const PrefabInstanceRecord& before,
                    const PrefabInstanceRecord& after) {
    for (const PropertyOverride& old : before.overrides) {
        const PropertyOverride* now =
            find_override(after, old.entity, old.component, old.property);
        if (now == nullptr) {
            add_change(out, Change{"override removed",
                                   address,
                                   override_key(old),
                                   property_text(old.value),
                                   {}});
            continue;
        }
        if (!(now->value == old.value)) {
            add_change(out, Change{"override", address, override_key(old),
                                   property_text(old.value),
                                   property_text(now->value)});
        }
    }
    for (const PropertyOverride& now : after.overrides) {
        if (find_override(before, now.entity, now.component, now.property) ==
            nullptr) {
            add_change(out, Change{"override added",
                                   address,
                                   override_key(now),
                                   {},
                                   property_text(now.value)});
        }
    }
}

/**
 * @brief Appends the changes of one node present in both versions.
 * @param out The array of rows.
 * @param registry The component types.
 * @param relative The document path.
 * @param before The earlier version.
 * @param after The later version.
 * @param node The node identity.
 */
void diff_node(Value& out, const ComponentRegistry& registry,
               const std::string& relative, const EntityDocument& before,
               const EntityDocument& after, Guid node) {
    const std::string address = format_address(relative, node);
    if (node_name(before, node) != node_name(after, node)) {
        add_change(out, Change{"renamed",
                               address,
                               {},
                               std::string{node_name(before, node)},
                               std::string{node_name(after, node)}});
    }
    if (node_parent(before, node) != node_parent(after, node)) {
        const Guid was = node_parent(before, node);
        const Guid now = node_parent(after, node);
        add_change(out, Change{"reparented",
                               address,
                               {},
                               was.valid() ? to_string(was) : std::string{},
                               now.valid() ? to_string(now) : std::string{}});
    }
    if (node_sibling_index(before, node) != node_sibling_index(after, node)) {
        add_change(out,
                   Change{"reordered",
                          address,
                          {},
                          std::to_string(node_sibling_index(before, node)),
                          std::to_string(node_sibling_index(after, node))});
    }
    if (node_active(before, node) != node_active(after, node)) {
        add_change(out, Change{"active",
                               address,
                               {},
                               node_active(before, node) ? "true" : "false",
                               node_active(after, node) ? "true" : "false"});
    }
    if (!(node_transform(before, node) == node_transform(after, node))) {
        add_change(
            out,
            Change{"transform",
                   address,
                   {},
                   write_json(from_transform(node_transform(before, node))),
                   write_json(from_transform(node_transform(after, node)))});
    }
    const EntityRecord* was_entity = find_entity(before, node);
    const EntityRecord* now_entity = find_entity(after, node);
    if (was_entity != nullptr && now_entity != nullptr) {
        diff_components(out, registry, address, *was_entity, *now_entity);
        return;
    }
    const PrefabInstanceRecord* was_instance = find_instance(before, node);
    const PrefabInstanceRecord* now_instance = find_instance(after, node);
    if (was_instance != nullptr && now_instance != nullptr) {
        diff_overrides(out, address, *was_instance, *now_instance);
    }
}

} // namespace

Value document_diff(const ComponentRegistry& registry,
                    const std::string& relative, const EntityDocument& before,
                    const EntityDocument& after) {
    Value out = Value::array();
    for (const NodeRef& node : node_order(before)) {
        if (!has_node(after, node.id)) {
            add_change(out, Change{"removed",
                                   format_address(relative, node.id),
                                   std::string{node_name(before, node.id)},
                                   {},
                                   {}});
        }
    }
    for (const NodeRef& node : node_order(after)) {
        if (!has_node(before, node.id)) {
            add_change(out, Change{"added",
                                   format_address(relative, node.id),
                                   std::string{node_name(after, node.id)},
                                   {},
                                   {}});
            continue;
        }
        diff_node(out, registry, relative, before, after, node.id);
    }
    return out;
}

Value settings_diff(const std::string& relative, const SceneSettings& before,
                    const SceneSettings& after) {
    Value out = Value::array();
    if (!(before == after)) {
        add_change(out, Change{"settings", relative, {}, {}, {}});
    }
    return out;
}

std::optional<EntityDocument> read_revision(const std::filesystem::path& root,
                                            const std::string& spec,
                                            authoring::DocumentKind kind,
                                            SceneSettings& settings,
                                            std::string& error) {
    const CommandOutput shown = run_git(root, {"show", spec});
    if (!shown.ok()) {
        error = shown.output.empty() ? "git show " + spec + " failed"
                                     : shown.output;
        return std::nullopt;
    }
    try {
        authoring::DocumentState state =
            authoring::read_document_text(kind, shown.output, settings);
        settings = state.settings;
        return std::move(state.content);
    } catch (const std::exception& reason) {
        error = reason.what();
        return std::nullopt;
    }
}

} // namespace voxel::cli
