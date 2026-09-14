#include "document/document_edit.hpp"

#include "document/document.hpp"

#include <algorithm>
#include <array>
#include <exception>
#include <memory>
#include <system_error>
#include <utility>
#include <voxel/component_adapter.hpp>

namespace voxel::editor {
namespace {

constexpr float marker_half_extent = 0.1F;

[[nodiscard]] std::optional<Aabb>
component_bounds(const ComponentAdapter& adapter, AssetLibrary& assets,
                 const ComponentRecord& record) {
    try {
        return adapter.local_bounds(assets, record);
    } catch (const std::exception&) {
        return std::nullopt;
    }
}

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

PrefabInstanceRecord prefab_instance(std::string name,
                                     const AssetReference& prefab) {
    PrefabInstanceRecord instance{};
    instance.id = generate_guid();
    instance.name = std::move(name);
    instance.prefab = prefab;
    return instance;
}

} // namespace voxel::editor
