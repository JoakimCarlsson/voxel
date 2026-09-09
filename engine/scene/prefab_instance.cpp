#include <stdexcept>
#include <voxel/prefab_instance.hpp>

namespace voxel {

namespace {

constexpr std::size_t max_instance_depth = 32;

struct InstanceContext {
    Scene& scene;
    AssetLibrary& assets;
    PrefabInstance& instance;
};

[[nodiscard]] const VoxObject& resolve_object(AssetLibrary& assets,
                                              const PrefabVox& vox) {
    const VoxModel& model = assets.vox_model(vox.file);
    if (!vox.object.empty()) {
        const VoxObject* named = model.find_object(vox.object);
        if (named == nullptr) {
            throw std::runtime_error{"vox file " + vox.file +
                                     " has no object named " + vox.object};
        }
        return *named;
    }
    if (model.objects().empty()) {
        throw std::runtime_error{"vox file " + vox.file + " has no objects"};
    }
    return model.objects().front();
}

void paint(VoxelGrid& grid, const VoxModel& model, const VoxObject& object) {
    grid.set_palette(model.palette());
    grid.set_cells(object.cells);
}

void add_vox(const InstanceContext& context, const PrefabNode& node,
             EntityHandle entity) {
    const VoxModel& model = context.assets.vox_model(node.vox.file);
    const VoxObject& object = resolve_object(context.assets, node.vox);
    if (node.vox.body == PrefabBodyKind::None) {
        const VoxelGridHandle handle =
            context.scene.create_voxel_grid(entity, object.dims);
        paint(context.scene.voxel_grid(handle), model, object);
        context.instance.grids.push_back(handle);
        return;
    }
    const VoxelBodyKind kind = node.vox.body == PrefabBodyKind::Dynamic
                                   ? VoxelBodyKind::Dynamic
                                   : VoxelBodyKind::Static;
    const VoxelBodyHandle body = context.scene.create_voxel_body(
        entity, VoxelBodyConfig{object.dims, {}, kind, node.vox.anchor_below});
    const VoxelGridHandle handle = context.scene.voxel_body_grid(body);
    paint(context.scene.voxel_grid(handle), model, object);
    context.instance.bodies.push_back(body);
}

void add_light(const InstanceContext& context, const PrefabNode& node,
               EntityHandle entity) {
    const PrefabLight& light = node.light;
    if (light.kind == PrefabLightKind::Directional) {
        const DirectionalLightHandle handle =
            context.scene.create_directional_light(entity);
        DirectionalLight& created = context.scene.directional_light(handle);
        created.set_color(light.color);
        created.set_energy(light.energy);
        created.set_angular_size(light.angular_size);
        created.set_shadow_enabled(light.shadow);
        context.instance.directional_lights.push_back(handle);
        return;
    }
    if (light.kind == PrefabLightKind::Spot) {
        const SpotLightHandle handle = context.scene.create_spot_light(entity);
        SpotLight& created = context.scene.spot_light(handle);
        created.set_color(light.color);
        created.set_energy(light.energy);
        created.set_range(light.range);
        created.set_angle(light.spot_angle_degrees);
        created.set_angle_blend(light.spot_angle_blend);
        created.set_size(light.size);
        created.set_shadow_enabled(light.shadow);
        context.instance.spot_lights.push_back(handle);
        return;
    }
    const PointLightHandle handle = context.scene.create_point_light(entity);
    PointLight& created = context.scene.point_light(handle);
    created.set_color(light.color);
    created.set_energy(light.energy);
    created.set_range(light.range);
    created.set_size(light.size);
    created.set_shadow_enabled(light.shadow);
    context.instance.point_lights.push_back(handle);
}

void build(const InstanceContext& context, const Prefab& prefab,
           EntityHandle root, std::size_t depth) {
    if (depth > max_instance_depth) {
        throw std::runtime_error{"prefab instances are nested too deeply"};
    }
    const std::span<const PrefabNode> nodes = prefab.nodes();
    std::vector<EntityHandle> entities;
    entities.reserve(nodes.size());
    for (const PrefabNode& node : nodes) {
        const EntityHandle parent =
            node.parent < 0 ? root
                            : entities[static_cast<std::size_t>(node.parent)];
        const EntityHandle entity = context.scene.create_entity(
            {node.name.empty() ? "Entity" + std::to_string(entities.size())
                               : node.name,
             node.transform, parent});
        entities.push_back(entity);
        context.instance.entities.push_back(entity);
        switch (node.kind) {
        case PrefabNodeKind::Group:
            break;
        case PrefabNodeKind::Vox:
            add_vox(context, node, entity);
            break;
        case PrefabNodeKind::Light:
            add_light(context, node, entity);
            break;
        case PrefabNodeKind::Location:
            context.instance.locations.push_back(PrefabLocation{
                node.name, context.scene.entity_global_transform(entity)});
            break;
        case PrefabNodeKind::Instance:
            if (!node.instance.empty()) {
                build(context, context.assets.prefab(node.instance), entity,
                      depth + 1);
            }
            break;
        }
    }
}

} // namespace

PrefabInstance instantiate_prefab(Scene& scene, AssetLibrary& assets,
                                  const Prefab& prefab,
                                  const PrefabInstanceConfig& config) {
    PrefabInstance instance;
    instance.root =
        scene.create_entity({config.name, config.transform, config.parent});
    instance.entities.push_back(instance.root);
    const InstanceContext context{scene, assets, instance};
    build(context, prefab, instance.root, 0);
    return instance;
}

void destroy_prefab_instance(Scene& scene, const PrefabInstance& instance) {
    if (scene.has_entity(instance.root)) {
        scene.destroy_entity(instance.root);
        return;
    }
    for (const VoxelBodyHandle body : instance.bodies) {
        if (scene.has_voxel_body(body)) {
            scene.destroy_voxel_body(body);
        }
    }
    for (const VoxelGridHandle grid : instance.grids) {
        if (scene.has_voxel_grid(grid)) {
            scene.destroy_voxel_grid(grid);
        }
    }
    for (const DirectionalLightHandle light : instance.directional_lights) {
        if (scene.has_directional_light(light)) {
            scene.destroy_directional_light(light);
        }
    }
    for (const PointLightHandle light : instance.point_lights) {
        if (scene.has_point_light(light)) {
            scene.destroy_point_light(light);
        }
    }
    for (const SpotLightHandle light : instance.spot_lights) {
        if (scene.has_spot_light(light)) {
            scene.destroy_spot_light(light);
        }
    }
}

} // namespace voxel
