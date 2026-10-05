#include "document/document_edit.hpp"

#include "document/document.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <exception>
#include <filesystem>
#include <memory>
#include <system_error>
#include <utility>
#include <voxel/component_adapter.hpp>
#include <voxel/document_file.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::authoring {
namespace {

constexpr float marker_half_extent = 0.1F;

/**
 * @brief Measures one component, treating an adapter failure as no extent.
 * @param adapter Adapter of the component type.
 * @param assets Asset library used to measure assets.
 * @param record Component to measure.
 */
[[nodiscard]] std::optional<Aabb>
component_bounds(const ComponentAdapter& adapter, AssetLibrary& assets,
                 const ComponentRecord& record) {
    try {
        return adapter.local_bounds(assets, record);
    } catch (const std::exception&) {
        return std::nullopt;
    }
}

/**
 * @brief Measures a prefab's content in its own space, recursing into nested
 * prefabs up to eight levels and falling back to the marker box on failure.
 * @param registry Component registry.
 * @param assets Asset library.
 * @param reference Prefab to measure.
 * @param depth Current nesting depth.
 */
[[nodiscard]] Aabb prefab_bounds(const ComponentRegistry& registry,
                                 AssetLibrary& assets,
                                 const AssetReference& reference,
                                 std::size_t depth) {
    if (depth > 8) {
        return marker_bounds();
    }
    try {
        const PrefabAsset& asset = assets.prefab(reference);
        std::optional<Aabb> result;
        for (const NodeRef& node : node_order(asset.content)) {
            const Transform global =
                node_global_transform(asset.content, node.id);
            Aabb local = marker_bounds();
            if (node.kind == NodeKind::Entity) {
                local = entity_local_bounds(
                    registry, assets, *find_entity(asset.content, node.id));
            } else {
                local = prefab_bounds(
                    registry, assets,
                    find_instance(asset.content, node.id)->prefab, depth + 1);
            }
            const Aabb world = transformed_bounds(global, local);
            result = result.has_value() ? merge(*result, world) : world;
        }
        return result.value_or(marker_bounds());
    } catch (const std::exception&) {
        return marker_bounds();
    }
}

} // namespace

Vec3 euler_degrees_from_basis(const Basis& basis) noexcept {
    const float pitch = std::asin(std::clamp(-basis.x.z, -1.0F, 1.0F));
    const float roll = std::atan2(basis.y.z, basis.z.z);
    const float yaw = std::atan2(basis.x.y, basis.x.x);
    return Vec3{degrees(roll), degrees(pitch), degrees(yaw)};
}

Basis basis_from_euler_degrees(Vec3 euler) noexcept {
    const Quat around_x =
        quat_from_axis_angle(Vec3{1.0F, 0.0F, 0.0F}, radians(euler.x));
    const Quat around_y =
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(euler.y));
    const Quat around_z =
        quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, radians(euler.z));
    return basis_from_quat(normalize(around_z * around_y * around_x));
}

Aabb marker_bounds() noexcept {
    return Aabb{
        Vec3{-marker_half_extent, -marker_half_extent, -marker_half_extent},
        Vec3{marker_half_extent, marker_half_extent, marker_half_extent}};
}

Aabb transformed_bounds(const Transform& transform,
                        const Aabb& local) noexcept {
    const std::array<Vec3, 8> corners{
        Vec3{local.min.x, local.min.y, local.min.z},
        Vec3{local.max.x, local.min.y, local.min.z},
        Vec3{local.min.x, local.max.y, local.min.z},
        Vec3{local.max.x, local.max.y, local.min.z},
        Vec3{local.min.x, local.min.y, local.max.z},
        Vec3{local.max.x, local.min.y, local.max.z},
        Vec3{local.min.x, local.max.y, local.max.z},
        Vec3{local.max.x, local.max.y, local.max.z}};
    Aabb result{transform_point(transform, corners[0]),
                transform_point(transform, corners[0])};
    for (const Vec3 corner : corners) {
        const Vec3 world = transform_point(transform, corner);
        result.min = min(result.min, world);
        result.max = max(result.max, world);
    }
    return result;
}

Aabb entity_local_bounds(const ComponentRegistry& registry,
                         AssetLibrary& assets, const EntityRecord& entity) {
    std::optional<Aabb> result;
    for (const ComponentRecord& component : entity.components) {
        const ComponentAdapter* adapter = registry.adapter(component.type);
        if (adapter == nullptr) {
            continue;
        }
        const std::optional<Aabb> bounds =
            component_bounds(*adapter, assets, component);
        if (bounds.has_value()) {
            result = result.has_value() ? merge(*result, *bounds) : *bounds;
        }
    }
    return result.value_or(marker_bounds());
}

Aabb node_local_bounds(const ComponentRegistry& registry, AssetLibrary& assets,
                       const EntityDocument& document, Guid node) {
    if (const EntityRecord* entity = find_entity(document, node)) {
        return entity_local_bounds(registry, assets, *entity);
    }
    if (const PrefabInstanceRecord* instance = find_instance(document, node)) {
        return prefab_bounds(registry, assets, instance->prefab, 0);
    }
    return marker_bounds();
}

Aabb node_subtree_local_bounds(const ComponentRegistry& registry,
                               AssetLibrary& assets,
                               const EntityDocument& document, Guid node) {
    if (!has_node(document, node)) {
        return marker_bounds();
    }
    Aabb result = node_local_bounds(registry, assets, document, node);
    const Transform to_local =
        inverse_orthonormal(node_global_transform(document, node));
    for (const NodeRef& member : subtree_nodes(document, node)) {
        if (member.id == node) {
            continue;
        }
        const Transform relative =
            to_local * node_global_transform(document, member.id);
        result = merge(
            result, transformed_bounds(relative,
                                       node_local_bounds(registry, assets,
                                                         document, member.id)));
    }
    return result;
}

Vec3 node_pivot(const ComponentRegistry& registry, AssetLibrary& assets,
                const EntityDocument& document, Guid node) {
    if (!has_node(document, node)) {
        return {};
    }
    return transform_point(
        node_global_transform(document, node),
        center(node_subtree_local_bounds(registry, assets, document, node)));
}

ComponentEdit added_component(const EntityRecord& entity,
                              const ComponentTypeDescriptor& type,
                              const ComponentRegistry& registry) {
    ComponentEdit edit{entity, {}, {}};
    std::string reason;
    if (!can_add_component(entity, type, reason)) {
        edit.error = reason;
        return edit;
    }
    const std::vector<std::string> missing =
        missing_requirements(entity, type, registry);
    for (auto required = missing.rbegin(); required != missing.rend();
         ++required) {
        const ComponentTypeDescriptor* prerequisite = registry.find(*required);
        if (prerequisite == nullptr) {
            edit.error = "required component " + *required + " is unavailable";
            return edit;
        }
        std::string nested;
        if (!can_add_component(edit.entity, *prerequisite, nested)) {
            edit.error = nested;
            return edit;
        }
        edit.entity.components.push_back(make_component(*prerequisite));
        edit.changed.push_back(*required);
    }
    edit.entity.components.push_back(make_component(type));
    edit.changed.push_back(type.key);
    return edit;
}

ComponentEdit removed_component(const EntityRecord& entity, Guid component,
                                const ComponentRegistry& registry,
                                bool with_dependents) {
    ComponentEdit edit{entity, {}, {}};
    const auto found = std::ranges::find_if(
        edit.entity.components, [component](const ComponentRecord& record) {
            return record.id == component;
        });
    if (found == edit.entity.components.end()) {
        edit.error = "no such component";
        return edit;
    }
    const std::string type = found->type;
    const ComponentTypeDescriptor* descriptor = registry.find(type);
    if (descriptor != nullptr && !descriptor->removable) {
        edit.error = descriptor->label + " cannot be removed";
        return edit;
    }
    const std::vector<std::string> dependents =
        component_dependents(edit.entity, type, registry);
    if (!dependents.empty() && !with_dependents) {
        edit.error = type + " is required by " + dependents.front();
        for (std::size_t index = 1; index < dependents.size(); ++index) {
            edit.error += ", " + dependents[index];
        }
        return edit;
    }
    std::vector<std::string> doomed{type};
    for (std::size_t index = 0; index < doomed.size(); ++index) {
        for (const std::string& dependent :
             component_dependents(edit.entity, doomed[index], registry)) {
            if (std::ranges::find(doomed, dependent) == doomed.end()) {
                doomed.push_back(dependent);
            }
        }
    }
    std::erase_if(
        edit.entity.components, [&doomed](const ComponentRecord& record) {
            return std::ranges::find(doomed, record.type) != doomed.end();
        });
    edit.changed = std::move(doomed);
    return edit;
}

std::vector<OverrideDiagnostic>
orphaned_overrides(const PrefabInstanceRecord& instance,
                   const EntityDocument& source,
                   const ComponentRegistry& registry) {
    std::vector<OverrideDiagnostic> found;
    for (const PropertyOverride& value : instance.overrides) {
        const EntityRecord* entity = find_entity(source, value.entity);
        if (entity == nullptr) {
            found.push_back(OverrideDiagnostic{
                value, "the prefab no longer has that entity"});
            continue;
        }
        const ComponentRecord* component =
            entity->find_component(value.component);
        if (component == nullptr) {
            found.push_back(OverrideDiagnostic{
                value, "the prefab no longer has that component"});
            continue;
        }
        const ComponentTypeDescriptor* type = registry.find(component->type);
        const PropertyDescriptor* property =
            type == nullptr ? nullptr : type->find_property(value.property);
        if (property == nullptr) {
            found.push_back(OverrideDiagnostic{
                value, "the component no longer has that property"});
            continue;
        }
        if (property->type != value.value.type) {
            found.push_back(
                OverrideDiagnostic{value, "the property changed type"});
        }
    }
    return found;
}

bool changed_on_disk(const std::filesystem::path& path,
                     std::filesystem::file_time_type opened_at) {
    if (path.empty() || opened_at == std::filesystem::file_time_type{}) {
        return false;
    }
    std::error_code failed;
    if (!std::filesystem::exists(path, failed)) {
        return false;
    }
    const std::filesystem::file_time_type stamp =
        std::filesystem::last_write_time(path, failed);
    return !failed && stamp != opened_at;
}

ReloadOutcome reload_document(Document& document, std::string& message) {
    const std::filesystem::path path = document.path();
    std::error_code failure;
    if (path.empty() || !std::filesystem::exists(path, failure)) {
        return ReloadOutcome::Unchanged;
    }
    if (!changed_on_disk(path, document.saved_at())) {
        return ReloadOutcome::Unchanged;
    }
    const std::string name = path.filename().string();
    if (document.modified()) {
        message = name + " changed on disk and has unsaved edits; save it "
                         "somewhere else or close it to take the new one";
        return ReloadOutcome::Conflict;
    }
    try {
        Document fresh = load_document(path);
        fresh.set_saved_at(std::filesystem::last_write_time(path, failure));
        const std::vector<Guid> selected{document.selection().nodes().begin(),
                                         document.selection().nodes().end()};
        document = std::move(fresh);
        for (const Guid node : selected) {
            document.selection().add(node);
        }
        document.selection().retain_valid(document.content());
        document.note_change(DocumentChange::Structure);
        message = "Reloaded " + name;
        return ReloadOutcome::Reloaded;
    } catch (const std::exception& problem) {
        message = "Could not reload " + name + ": " + problem.what();
        return ReloadOutcome::Failed;
    }
}

void preview_node_transform(Document& document, Guid node,
                            const Transform& transform) {
    if (const EntityRecord* record = find_entity(document.content(), node)) {
        EntityRecord updated = *record;
        updated.transform = transform;
        document.preview_entity(node, updated);
        return;
    }
    if (const PrefabInstanceRecord* record =
            find_instance(document.content(), node)) {
        PrefabInstanceRecord updated = *record;
        updated.transform = transform;
        document.preview_instance(node, updated);
    }
}

void commit_node_transform(Document& document, Guid node,
                           const Transform& before, const Transform& after,
                           const char* name) {
    if (before == after) {
        return;
    }
    if (const EntityRecord* record = find_entity(document.content(), node)) {
        EntityRecord original = *record;
        original.transform = before;
        EntityRecord updated = *record;
        updated.transform = after;
        document.apply(std::make_unique<SetEntityCommand>(
            std::move(original), std::move(updated), name,
            DocumentChange::Node));
        return;
    }
    if (const PrefabInstanceRecord* record =
            find_instance(document.content(), node)) {
        PrefabInstanceRecord original = *record;
        original.transform = before;
        PrefabInstanceRecord updated = *record;
        updated.transform = after;
        document.apply(std::make_unique<SetInstanceCommand>(
            std::move(original), std::move(updated), name,
            DocumentChange::Node));
    }
}

EntityRecord vox_entity(const ComponentRegistry& registry, std::string name,
                        const AssetReference& model) {
    EntityRecord entity = make_entity(std::move(name));
    const ComponentTypeDescriptor* type =
        registry.find(component_keys::voxel_model);
    if (type == nullptr) {
        return entity;
    }
    ComponentRecord component = make_component(*type);
    component.set("asset", make_asset_ref(model));
    entity.components.push_back(std::move(component));
    return entity;
}

/**
 * @brief Creates an entity with an audio source component referring to a
 * resource.
 * @param registry Component registry.
 * @param name Entity name.
 * @param resource Audio asset.
 */
EntityRecord audio_entity(const ComponentRegistry& registry, std::string name,
                          const AssetReference& resource) {
    EntityRecord entity = make_entity(std::move(name));
    const ComponentTypeDescriptor* type =
        registry.find(component_keys::audio_source);
    if (type == nullptr) {
        return entity;
    }
    ComponentRecord component = make_component(*type);
    component.set("resource", make_asset_ref(resource));
    entity.components.push_back(std::move(component));
    return entity;
}

/**
 * @brief Creates an entity with a particle emitter component referring to an
 * effect.
 * @param registry Component registry.
 * @param name Entity name.
 * @param effect Particle effect asset.
 */
EntityRecord particles_entity(const ComponentRegistry& registry,
                              std::string name, const AssetReference& effect) {
    EntityRecord entity = make_entity(std::move(name));
    const ComponentTypeDescriptor* type =
        registry.find(component_keys::particle_emitter);
    if (type == nullptr) {
        return entity;
    }
    ComponentRecord component = make_component(*type);
    component.set("effect", make_asset_ref(effect));
    entity.components.push_back(std::move(component));
    return entity;
}

PrefabInstanceRecord prefab_instance(std::string name,
                                     const AssetReference& prefab) {
    PrefabInstanceRecord instance{};
    instance.id = generate_guid();
    instance.name = std::move(name);
    instance.prefab = prefab;
    return instance;
}

std::vector<CreateEntry> create_entries(const ComponentRegistry& registry) {
    std::vector<CreateEntry> entries;
    for (const ComponentTypeDescriptor& type : registry.types()) {
        entries.push_back(CreateEntry{type.category, type.label, type.key});
    }
    return entries;
}

Guid interface_parent(const EntityDocument& document,
                      const ComponentRegistry& registry, Guid selected) {
    Guid node = selected;
    while (node.valid()) {
        const EntityRecord* record = find_entity(document, node);
        if (record != nullptr) {
            for (const ComponentRecord& component : record->components) {
                if (is_ui_component(registry, component.type)) {
                    return node;
                }
            }
        }
        node = node_parent(document, node);
    }
    return Guid{};
}

Guid creation_parent(const EntityDocument& document,
                     const ComponentRegistry& registry, Guid selected,
                     std::string_view type, bool as_child) {
    if (is_ui_component(registry, type)) {
        return interface_parent(document, registry, selected);
    }
    return as_child ? selected : Guid{};
}

Guid create_entity(Document& document, const ComponentRegistry& registry,
                   const EntityRequest& request, std::string& error) {
    DocumentState next = document.state();
    Guid parent = request.parent;
    if (!has_node(next.content, parent)) {
        parent = Guid{};
    }
    const ComponentTypeDescriptor* descriptor =
        request.type.empty() ? nullptr : registry.find(request.type);
    if (!request.type.empty() && descriptor == nullptr) {
        error = "no component type named " + request.type;
        return Guid{};
    }
    const std::string wanted =
        descriptor == nullptr ? std::string{"Entity"} : descriptor->label;
    EntityRecord entity = make_entity(unique_node_name(
        next.content, request.name.empty() ? wanted : request.name));
    entity.parent = parent;
    entity.order = next_sibling_order(next.content, parent);
    if (descriptor != nullptr) {
        const ComponentEdit edit =
            added_component(entity, *descriptor, registry);
        if (!edit.ok()) {
            error = edit.error;
            return Guid{};
        }
        entity = edit.entity;
    }
    const Guid added = entity.id;
    next.content.entities.push_back(std::move(entity));
    document.apply(std::make_unique<ReplaceStateCommand>(
        std::move(next), "Create " + wanted, added));
    document.selection().set(added);
    return added;
}

void rename_node(Document& document, Guid node, const std::string& wanted) {
    if (!has_node(document.content(), node) || wanted.empty()) {
        return;
    }
    if (node_name(document.content(), node) == wanted) {
        return;
    }
    if (const EntityRecord* record = find_entity(document.content(), node)) {
        EntityRecord after = *record;
        after.name = wanted;
        document.apply(std::make_unique<SetEntityCommand>(
            *record, std::move(after), "Rename", DocumentChange::Node));
        return;
    }
    const PrefabInstanceRecord* record =
        find_instance(document.content(), node);
    if (record == nullptr) {
        return;
    }
    PrefabInstanceRecord after = *record;
    after.name = wanted;
    document.apply(std::make_unique<SetInstanceCommand>(
        *record, std::move(after), "Rename", DocumentChange::Node));
}

void remove_nodes(Document& document, std::span<const Guid> nodes,
                  std::string name) {
    const std::vector<Guid> roots = selection_roots(document.content(), nodes);
    if (roots.empty()) {
        return;
    }
    DocumentState next = document.state();
    next.content = removed_nodes(next.content, roots);
    document.apply(std::make_unique<ReplaceStateCommand>(std::move(next),
                                                         std::move(name)));
    document.selection().clear();
}

void set_instance_override(Document& document, Guid node,
                           const ComponentTarget& target,
                           const std::string& property,
                           const PropertyValue& value) {
    const PrefabInstanceRecord* record =
        find_instance(document.content(), node);
    if (record == nullptr) {
        return;
    }
    PrefabInstanceRecord after = *record;
    for (PropertyOverride& existing : after.overrides) {
        if (existing.entity == target.entity &&
            existing.component == target.component &&
            existing.property == property) {
            existing.value = value;
            document.apply(std::make_unique<SetInstanceCommand>(
                *record, std::move(after), "Override",
                DocumentChange::Structure));
            return;
        }
    }
    after.overrides.push_back(
        PropertyOverride{target.entity, target.component, property, value});
    document.apply(std::make_unique<SetInstanceCommand>(
        *record, std::move(after), "Override", DocumentChange::Structure));
}

void clear_instance_override(Document& document, Guid node,
                             const ComponentTarget& target,
                             const std::string& property) {
    const PrefabInstanceRecord* record =
        find_instance(document.content(), node);
    if (record == nullptr) {
        return;
    }
    PrefabInstanceRecord after = *record;
    std::erase_if(after.overrides, [&](const PropertyOverride& existing) {
        return existing.entity == target.entity &&
               existing.component == target.component &&
               existing.property == property;
    });
    if (after.overrides.size() == record->overrides.size()) {
        return;
    }
    document.apply(std::make_unique<SetInstanceCommand>(
        *record, std::move(after), "Revert Override",
        DocumentChange::Structure));
}

void clear_instance_overrides(Document& document, Guid node) {
    const PrefabInstanceRecord* record =
        find_instance(document.content(), node);
    if (record == nullptr || record->overrides.empty()) {
        return;
    }
    PrefabInstanceRecord after = *record;
    after.overrides.clear();
    document.apply(std::make_unique<SetInstanceCommand>(
        *record, std::move(after), "Apply Prefab", DocumentChange::Structure));
}

bool merge_overrides(const PrefabInstanceRecord& instance,
                     EntityDocument& source) {
    EntityDocument updated = effective_document(source, instance);
    if (updated == source) {
        return false;
    }
    source = std::move(updated);
    return true;
}

std::vector<Guid> unpack_instance(Document& document, Guid node,
                                  const EntityDocument& source,
                                  std::string& error) {
    const PrefabInstanceRecord* found = find_instance(document.content(), node);
    if (found == nullptr) {
        error = "that node is not a prefab instance";
        return {};
    }
    const PrefabInstanceRecord record = *found;
    DocumentState next = document.state();
    const EntityDocument content = effective_document(source, record);
    const std::vector<Guid> added =
        inserted_document(next.content, content, record.parent);
    for (const Guid root : added) {
        EntityRecord* entity = find_entity(next.content, root);
        if (entity == nullptr) {
            continue;
        }
        entity->transform = record.transform * entity->transform;
        entity->order = record.order;
        entity->active = entity->active && record.active;
    }
    if (added.size() == 1) {
        set_node_name(next.content, added.front(), record.name);
    }
    const std::array<Guid, 1> removed{node};
    next.content = removed_nodes(next.content, removed);
    document.apply(std::make_unique<ReplaceStateCommand>(std::move(next),
                                                         "Unpack Prefab"));
    document.selection().clear();
    return added;
}

PrefabExtract extracted_prefab(const EntityDocument& document,
                               std::span<const Guid> nodes) {
    PrefabExtract result;
    const std::vector<Guid> roots = selection_roots(document, nodes);
    if (roots.empty()) {
        result.error = "Name the nodes to extract";
        return result;
    }
    result.asset.content = extracted_nodes(document, roots);
    for (const EntityRecord& entity : result.asset.content.entities) {
        for (const ComponentRecord& component : entity.components) {
            for (const PropertyEntry& entry : component.properties) {
                if (entry.value.type != PropertyType::EntityRef &&
                    entry.value.type != PropertyType::ComponentRef) {
                    continue;
                }
                if (entry.value.entity.entity.valid() &&
                    !has_node(result.asset.content,
                              entry.value.entity.entity)) {
                    result.error = "Clear the reference " + entry.key + " on " +
                                   entity.name +
                                   " before extracting a prefab: it leaves "
                                   "the selection";
                    return result;
                }
            }
        }
    }
    return result;
}

Guid create_empty_parent(Document& document, std::span<const Guid> nodes) {
    const std::vector<Guid> roots = selection_roots(document.content(), nodes);
    if (roots.empty()) {
        return Guid{};
    }
    const Guid parent = node_parent(document.content(), roots.front());
    for (const Guid root : roots) {
        if (node_parent(document.content(), root) != parent) {
            return Guid{};
        }
    }

    DocumentState next = document.state();
    EntityRecord group = make_entity(unique_node_name(next.content, "Group"));
    group.parent = parent;
    group.order = next_sibling_order(next.content, parent);
    Vec3 centre{};
    for (const Guid root : roots) {
        centre = centre + node_transform(next.content, root).origin;
    }
    group.transform.origin = centre * (1.0F / static_cast<float>(roots.size()));
    const Guid added = group.id;
    const std::size_t index = node_sibling_index(next.content, roots.front());
    next.content.entities.push_back(std::move(group));
    set_node_sibling_index(next.content, added, index);
    std::size_t child = 0;
    for (const Guid root : roots) {
        move_node(next.content, root, added, child++, true);
    }
    document.apply(std::make_unique<ReplaceStateCommand>(
        std::move(next), "Create Empty Parent", added));
    document.selection().set(added);
    return added;
}

void move_nodes(Document& document, std::span<const Guid> nodes, Guid parent,
                std::size_t index) {
    const std::vector<Guid> roots = selection_roots(document.content(), nodes);
    if (roots.empty()) {
        return;
    }
    DocumentState next = document.state();
    if (parent.valid() && !has_node(next.content, parent)) {
        return;
    }
    std::size_t slot = index;
    for (const Guid root : roots) {
        if (root == parent || is_ancestor(next.content, root, parent)) {
            continue;
        }
        const bool same = node_parent(next.content, root) == parent;
        const std::size_t from = node_sibling_index(next.content, root);
        if (same && from < slot) {
            --slot;
        }
        move_node(next.content, root, parent, slot, true);
        ++slot;
    }
    if (next.content == document.content()) {
        return;
    }
    document.apply(
        std::make_unique<ReplaceStateCommand>(std::move(next), "Reorder"));
}

void set_nodes_active(Document& document, std::span<const Guid> nodes,
                      bool active) {
    DocumentState next = document.state();
    for (const Guid node : nodes) {
        set_node_active(next.content, node, active);
    }
    if (next.content == document.content()) {
        return;
    }
    document.apply(std::make_unique<ReplaceStateCommand>(
        std::move(next), active ? "Activate" : "Deactivate"));
}

std::vector<Guid> insert_nodes(Document& document, const EntityDocument& source,
                               Guid parent, const char* name) {
    if (source.empty()) {
        return {};
    }
    DocumentState next = document.state();
    if (!has_node(next.content, parent)) {
        parent = Guid{};
    }
    const std::vector<Guid> added =
        inserted_document(next.content, source, parent);
    document.apply(
        std::make_unique<ReplaceStateCommand>(std::move(next), name));
    return added;
}

Guid instantiate_asset(Document& document, const ComponentRegistry& registry,
                       const AssetLibrary& assets, const std::string& relative,
                       Guid parent, std::string& error) {
    const EntryKind kind = entry_kind_of(std::filesystem::path{relative});
    if (!is_placeable_entry(kind)) {
        error = relative + " cannot be placed in a document";
        return Guid{};
    }
    const AssetReference reference{assets.index().id_for(relative), relative};
    if (!reference.asset.valid()) {
        error = "No .meta sidecar for " + relative;
        return Guid{};
    }
    DocumentState next = document.state();
    if (!has_node(next.content, parent)) {
        parent = Guid{};
    }
    const std::string name = std::filesystem::path{relative}.stem().string();
    Guid added{};
    if (kind == EntryKind::Prefab || kind == EntryKind::Ui) {
        PrefabInstanceRecord instance =
            prefab_instance(unique_node_name(next.content, name), reference);
        instance.parent = parent;
        instance.order = next_sibling_order(next.content, parent);
        added = instance.id;
        next.content.instances.push_back(std::move(instance));
    } else {
        const std::string unique = unique_node_name(next.content, name);
        EntityRecord created =
            (kind == EntryKind::Audio || kind == EntryKind::AudioResource)
                ? audio_entity(registry, unique, reference)
            : kind == EntryKind::Particles
                ? particles_entity(registry, unique, reference)
                : vox_entity(registry, unique, reference);
        created.parent = parent;
        created.order = next_sibling_order(next.content, parent);
        added = created.id;
        next.content.entities.push_back(std::move(created));
    }
    document.apply(std::make_unique<ReplaceStateCommand>(std::move(next),
                                                         "Add Asset", added));
    document.selection().set(added);
    return added;
}

void set_component_enabled(Document& document, const ComponentTarget& target,
                           bool enabled) {
    const EntityRecord* record = find_entity(document.content(), target.entity);
    if (record == nullptr) {
        return;
    }
    EntityRecord after = *record;
    for (ComponentRecord& part : after.components) {
        if (part.id == target.component) {
            part.enabled = enabled;
        }
    }
    if (after == *record) {
        return;
    }
    document.apply(std::make_unique<SetEntityCommand>(
        *record, std::move(after),
        enabled ? "Enable Component" : "Disable Component",
        DocumentChange::Structure));
}

void reset_component(Document& document, const ComponentRegistry& registry,
                     const ComponentTarget& target) {
    const EntityRecord* record = find_entity(document.content(), target.entity);
    if (record == nullptr) {
        return;
    }
    EntityRecord after = *record;
    for (ComponentRecord& part : after.components) {
        if (part.id != target.component) {
            continue;
        }
        const ComponentTypeDescriptor* type = registry.find(part.type);
        if (type == nullptr) {
            return;
        }
        ComponentRecord fresh = make_component(*type);
        fresh.id = part.id;
        fresh.enabled = part.enabled;
        part = std::move(fresh);
    }
    if (after == *record) {
        return;
    }
    document.apply(std::make_unique<SetEntityCommand>(
        *record, std::move(after), "Reset Component",
        DocumentChange::Structure));
}

void move_component(Document& document, const ComponentTarget& target,
                    std::ptrdiff_t delta) {
    const EntityRecord* record = find_entity(document.content(), target.entity);
    if (record == nullptr || delta == 0) {
        return;
    }
    EntityRecord after = *record;
    const auto begin = after.components.begin();
    const auto found = std::ranges::find(after.components, target.component,
                                         &ComponentRecord::id);
    if (found == after.components.end()) {
        return;
    }
    const auto count = static_cast<std::ptrdiff_t>(after.components.size());
    const std::ptrdiff_t from = found - begin;
    const std::ptrdiff_t to =
        std::clamp(from + delta, std::ptrdiff_t{0}, count - 1);
    if (from == to) {
        return;
    }
    if (to > from) {
        std::rotate(begin + from, begin + from + 1, begin + to + 1);
    } else {
        std::rotate(begin + to, begin + from, begin + from + 1);
    }
    document.apply(std::make_unique<SetEntityCommand>(
        *record, std::move(after), "Move Component",
        DocumentChange::Structure));
}

bool paste_component_values(Document& document, const ComponentTarget& target,
                            const ComponentRecord& source, std::string& error) {
    const EntityRecord* record = find_entity(document.content(), target.entity);
    if (record == nullptr) {
        return false;
    }
    EntityRecord after = *record;
    for (ComponentRecord& part : after.components) {
        if (part.id != target.component) {
            continue;
        }
        if (part.type != source.type) {
            error =
                "the clipboard holds a " + source.type + ", not a " + part.type;
            return false;
        }
        part.properties = source.properties;
        part.enabled = source.enabled;
    }
    if (after == *record) {
        return true;
    }
    document.apply(std::make_unique<SetEntityCommand>(
        *record, std::move(after), "Paste Component Values",
        DocumentChange::Structure));
    return true;
}

} // namespace voxel::authoring
