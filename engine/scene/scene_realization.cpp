#include <algorithm>
#include <stdexcept>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/component_adapter.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_realization.hpp>

namespace voxel {
namespace {

constexpr std::size_t max_instance_depth = 32;

struct Builder {
    const RealizeInput& input;
    Realization& out;
    bool activate_camera{false};
    std::vector<EntityHandle> created;

    [[nodiscard]] EntityHandle create(EntityConfig config) {
        const EntityHandle handle =
            input.scene.create_entity(std::move(config));
        created.push_back(handle);
        return handle;
    }
};

[[nodiscard]] const PropertyOverride*
find_override(const PrefabInstanceRecord& instance, Guid entity, Guid component,
              std::string_view property) noexcept {
    for (const PropertyOverride& value : instance.overrides) {
        if (value.entity == entity && value.component == component &&
            value.property == property) {
            return &value;
        }
    }
    return nullptr;
}

[[nodiscard]] EntityRecord
effective_entity(const EntityRecord& source,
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

void build(Builder& builder, const EntityDocument& document, EntityHandle root,
           const std::vector<Guid>& path, const PrefabInstanceRecord* instance,
           std::size_t depth);

void realize_components(Builder& builder, const EntityRecord& record,
                        EntityHandle handle, const std::vector<Guid>& path) {
    for (const ComponentRecord& component : record.components) {
        if (!component.enabled) {
            continue;
        }
        const ComponentTypeDescriptor* type =
            builder.input.registry.find(component.type);
        if (type == nullptr) {
            builder.out.diagnostics.push_back("component type " +
                                              component.type + " on " +
                                              record.name + " is unavailable");
            continue;
        }
        const ComponentAdapter* adapter =
            builder.input.registry.adapter(component.type);
        if (adapter == nullptr) {
            builder.out.behaviors.push_back(
                RealizedBehavior{path, record.id, handle, component});
            continue;
        }
        adapter->create(ComponentContext{builder.input.scene,
                                         builder.input.assets, handle, record,
                                         component});
        if (component.type == component_keys::camera) {
            const CameraHandle camera = builder.input.scene.find_camera(handle);
            if (camera.valid()) {
                builder.out.cameras.push_back(camera);
                if (builder.activate_camera &&
                    property_bool(component, "current", false)) {
                    builder.input.scene.set_current_camera(camera);
                }
            }
        }
    }
}

void build(Builder& builder, const EntityDocument& document, EntityHandle root,
           const std::vector<Guid>& path, const PrefabInstanceRecord* instance,
           std::size_t depth) {
    if (depth > max_instance_depth) {
        throw std::runtime_error{"prefab instances are nested too deeply"};
    }
    std::vector<std::pair<Guid, EntityHandle>> handles;
    handles.reserve(document.entities.size());

    for (const NodeRef& node : node_order(document)) {
        if (node.kind != NodeKind::Entity) {
            continue;
        }
        const EntityRecord& source = *find_entity(document, node.id);
        const EntityRecord record = effective_entity(source, instance);
        EntityHandle parent = root;
        for (const std::pair<Guid, EntityHandle>& known : handles) {
            if (known.first == record.parent) {
                parent = known.second;
            }
        }
        if (record.parent.valid() && parent == root) {
            const PrefabInstanceRecord* owner =
                find_instance(document, record.parent);
            if (owner != nullptr) {
                for (const RealizedEntity& entry : builder.out.entities) {
                    if (entry.entity == owner->id && entry.instances == path) {
                        parent = entry.handle;
                    }
                }
            }
        }
        EntityConfig config;
        config.name = record.name.empty() ? std::string{"Entity"} : record.name;
        config.transform = record.transform;
        config.parent = parent;
        config.active = record.active;
        const EntityHandle handle = builder.create(std::move(config));
        handles.emplace_back(record.id, handle);
        for (const std::string& group : record.groups) {
            builder.input.scene.add_entity_to_group(handle, group);
        }
        builder.out.entities.push_back(RealizedEntity{path, record.id, handle});
        realize_components(builder, record, handle, path);
    }

    for (const PrefabInstanceRecord& source : document.instances) {
        PrefabInstanceRecord nested = source;
        if (instance != nullptr) {
            if (const PropertyOverride* value =
                    find_override(*instance, source.id, Guid{}, "transform")) {
                nested.transform = value->value.transform;
            }
            if (const PropertyOverride* value =
                    find_override(*instance, source.id, Guid{}, "active")) {
                nested.active = value->value.boolean;
            }
        }
        EntityHandle parent = root;
        for (const std::pair<Guid, EntityHandle>& known : handles) {
            if (known.first == nested.parent) {
                parent = known.second;
            }
        }
        EntityConfig config;
        config.name = nested.name.empty() ? std::string{"Prefab"} : nested.name;
        config.transform = nested.transform;
        config.parent = parent;
        config.active = nested.active;
        const EntityHandle handle = builder.create(std::move(config));
        builder.out.entities.push_back(RealizedEntity{path, nested.id, handle});

        const PrefabAsset& asset = builder.input.assets.prefab(nested.prefab);
        std::vector<Guid> child_path = path;
        child_path.push_back(nested.id);
        build(builder, asset.content, handle, child_path, &nested, depth + 1);
    }
}

} // namespace

Realization realize_document(const RealizeInput& input,
                             const EntityDocument& document,
                             const RealizeConfig& config) {
    Realization result;
    Builder builder{input, result, config.activate_camera, {}};
    try {
        EntityHandle root = config.parent;
        if (config.create_root) {
            EntityConfig entity;
            entity.name = config.name;
            entity.transform = config.transform;
            entity.parent = config.parent;
            root = builder.create(std::move(entity));
            result.root = root;
        }
        build(builder, document, root, {}, nullptr, 0);
    } catch (...) {
        for (auto handle = builder.created.rbegin();
             handle != builder.created.rend(); ++handle) {
            if (input.scene.has_entity(*handle)) {
                input.scene.destroy_entity(*handle);
            }
        }
        throw;
    }
    if (config.activate_camera && !result.cameras.empty() &&
        !input.scene.has_camera(input.scene.current_camera())) {
        input.scene.set_current_camera(result.cameras.front());
    }
    return result;
}

Realization realize_scene(const RealizeInput& input, const SceneAsset& asset) {
    RealizeConfig config;
    config.create_root = false;
    config.activate_camera = true;
    apply_environment(asset.settings.environment, input.scene.environment());
    input.scene.destruction_settings() = asset.settings.destruction;
    Realization result = realize_document(input, asset.content, config);
    if (asset.settings.starting_camera.valid()) {
        const EntityHandle entity =
            realized_entity(result, {}, asset.settings.starting_camera);
        const CameraHandle camera = input.scene.find_camera(entity);
        if (camera.valid()) {
            input.scene.set_current_camera(camera);
        }
    }
    return result;
}

void destroy_realization(Scene& scene, const Realization& realization) {
    if (realization.root.valid() && scene.has_entity(realization.root)) {
        scene.destroy_entity(realization.root);
        return;
    }
    for (const RealizedEntity& entry : realization.entities) {
        if (entry.instances.empty() && scene.has_entity(entry.handle)) {
            scene.destroy_entity(entry.handle);
        }
    }
}

EntityHandle realized_entity(const Realization& realization,
                             std::span<const Guid> instances,
                             Guid entity) noexcept {
    for (const RealizedEntity& entry : realization.entities) {
        if (entry.entity != entity ||
            entry.instances.size() != instances.size()) {
            continue;
        }
        if (std::equal(entry.instances.begin(), entry.instances.end(),
                       instances.begin())) {
            return entry.handle;
        }
    }
    return {};
}

EntityHandle resolve_entity_reference(const Realization& realization,
                                      std::span<const Guid> context,
                                      const EntityReference& reference) {
    std::vector<Guid> path{context.begin(), context.end()};
    path.insert(path.end(), reference.instances.begin(),
                reference.instances.end());
    return realized_entity(realization, path, reference.entity);
}

void attach_voxel_body(Scene& scene, EntityHandle entity,
                       const VoxelBodyConfig& config) {
    if (scene.find_voxel_body(entity).valid()) {
        return;
    }
    std::vector<MaterialId> cells;
    std::vector<Material> palette;
    const VoxelGridHandle existing = scene.find_voxel_grid(entity);
    if (existing.valid()) {
        const VoxelGrid& grid = scene.voxel_grid(existing);
        cells.assign(grid.materials().begin(), grid.materials().end());
        palette.assign(grid.palette().begin(), grid.palette().end());
        scene.destroy_voxel_grid(existing);
    }
    const VoxelBodyHandle body = scene.create_voxel_body(entity, config);
    if (cells.empty()) {
        return;
    }
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(body));
    grid.set_palette(palette);
    grid.set_cells(cells);
}

void detach_voxel_body(Scene& scene, EntityHandle entity) {
    const VoxelBodyHandle body = scene.find_voxel_body(entity);
    if (!body.valid()) {
        return;
    }
    const VoxelGrid& source = scene.voxel_grid(scene.voxel_body_grid(body));
    const GridDims dims = source.dims();
    const std::vector<MaterialId> cells{source.materials().begin(),
                                        source.materials().end()};
    const std::vector<Material> palette{source.palette().begin(),
                                        source.palette().end()};
    scene.destroy_voxel_body(body);
    const VoxelGridHandle grid = scene.create_voxel_grid(entity, dims);
    VoxelGrid& created = scene.voxel_grid(grid);
    created.set_palette(palette);
    created.set_cells(cells);
}

} // namespace voxel
