#include "preview/preview.hpp"

#include "document/prefab_edit.hpp"
#include "preview/node_index.hpp"

#include <algorithm>
#include <array>
#include <exception>
#include <span>
#include <voxel/voxel_grid.hpp>

namespace voxel::editor {
namespace {

constexpr float marker_half_extent = 0.1F;

[[nodiscard]] Aabb marker_bounds() noexcept {
    return Aabb{
        Vec3{-marker_half_extent, -marker_half_extent, -marker_half_extent},
        Vec3{marker_half_extent, marker_half_extent, marker_half_extent}};
}

[[nodiscard]] Aabb transformed_bounds(const Transform& transform,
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

void apply_camera(Scene& scene, EntityHandle entity,
                  const PrefabCamera& source) {
    const CameraHandle handle = scene.find_camera(entity);
    if (!handle.valid()) {
        return;
    }
    Camera& target = scene.camera(handle);
    target.set_projection_mode(source.mode);
    target.set_keep_aspect(source.keep_aspect);
    target.set_fov_degrees(source.fov_degrees);
    target.set_size(source.size);
    target.set_clip_range(ClipRange{source.z_near, source.z_far});
    target.set_h_offset(source.h_offset);
    target.set_v_offset(source.v_offset);
}

void apply_light(Scene& scene, EntityHandle entity, const PrefabLight& light) {
    if (const DirectionalLightHandle handle =
            scene.find_directional_light(entity);
        handle.valid()) {
        DirectionalLight& target = scene.directional_light(handle);
        target.set_color(light.color);
        target.set_energy(light.energy);
        target.set_angular_size(light.angular_size);
        target.set_shadow_enabled(light.shadow);
        return;
    }
    if (const PointLightHandle handle = scene.find_point_light(entity);
        handle.valid()) {
        PointLight& target = scene.point_light(handle);
        target.set_color(light.color);
        target.set_energy(light.energy);
        target.set_range(light.range);
        target.set_size(light.size);
        target.set_shadow_enabled(light.shadow);
        return;
    }
    if (const SpotLightHandle handle = scene.find_spot_light(entity);
        handle.valid()) {
        SpotLight& target = scene.spot_light(handle);
        target.set_color(light.color);
        target.set_energy(light.energy);
        target.set_range(light.range);
        target.set_size(light.size);
        target.set_angle(light.spot_angle_degrees);
        target.set_angle_blend(light.spot_angle_blend);
        target.set_shadow_enabled(light.shadow);
    }
}

} // namespace

Aabb node_local_bounds(AssetLibrary& assets, const PrefabNode& node) {
    if (node.kind != PrefabNodeKind::Vox || node.vox.file.empty()) {
        return marker_bounds();
    }
    try {
        const VoxModel& model = assets.vox_model(node.vox.file);
        const VoxObject* object =
            node.vox.object.empty()
                ? (model.objects().empty() ? nullptr : &model.objects().front())
                : model.find_object(node.vox.object);
        if (object == nullptr) {
            return marker_bounds();
        }
        const float size = VoxelGrid::voxel_size_meters;
        return Aabb{Vec3{}, Vec3{static_cast<float>(object->dims.x) * size,
                                 static_cast<float>(object->dims.y) * size,
                                 static_cast<float>(object->dims.z) * size}};
    } catch (const std::exception&) {
        return marker_bounds();
    }
}

Aabb node_subtree_local_bounds(AssetLibrary& assets, const Prefab& prefab,
                               std::int32_t node) {
    if (!is_valid_node(prefab, node)) {
        return marker_bounds();
    }
    const std::span<const PrefabNode> nodes = prefab.nodes();
    Aabb result =
        node_local_bounds(assets, nodes[static_cast<std::size_t>(node)]);
    const Transform to_local =
        inverse_orthonormal(global_transform(prefab, node));
    for (const std::int32_t member : subtree_nodes(prefab, node)) {
        if (member == node) {
            continue;
        }
        const PrefabNode& source = nodes[static_cast<std::size_t>(member)];
        const Transform relative = to_local * global_transform(prefab, member);
        result = merge(
            result,
            transformed_bounds(relative, node_local_bounds(assets, source)));
    }
    return result;
}

Vec3 node_pivot(AssetLibrary& assets, const Prefab& prefab, std::int32_t node) {
    if (!is_valid_node(prefab, node)) {
        return {};
    }
    return transform_point(
        global_transform(prefab, node),
        center(node_subtree_local_bounds(assets, prefab, node)));
}

Preview::Preview(AssetLibrary& assets) : assets_{&assets} {}

void Preview::rebuild(Scene& scene, const Document& document) {
    clear(scene);
    error_.clear();
    if (document.prefab().empty()) {
        built_ = true;
        return;
    }
    try {
        PrefabInstanceConfig config;
        config.name = document.title();
        instance_ =
            instantiate_prefab(scene, *assets_, document.prefab(), config);
        node_entities_ =
            map_prefab_nodes(*assets_, document.prefab(), instance_.entities);
        built_ = true;
    } catch (const std::exception& failure) {
        error_ = failure.what();
        clear(scene);
    }
}

void Preview::clear(Scene& scene) {
    if (instance_.root.valid()) {
        destroy_prefab_instance(scene, instance_);
    }
    instance_ = PrefabInstance{};
    node_entities_.clear();
    built_ = false;
}

void Preview::sync_node(Scene& scene, const Document& document,
                        std::int32_t node) const {
    const EntityHandle entity = entity_for(node);
    if (!entity.valid() || !scene.has_entity(entity)) {
        return;
    }
    const PrefabNode& source =
        document.prefab().nodes()[static_cast<std::size_t>(node)];
    scene.set_entity_transform(entity, source.transform);
    scene.set_entity_name(entity, source.name);
    if (source.kind == PrefabNodeKind::Light) {
        apply_light(scene, entity, source.light);
    } else if (source.kind == PrefabNodeKind::Camera) {
        apply_camera(scene, entity, source.camera);
    }
}

EntityHandle Preview::root() const noexcept {
    return instance_.root;
}

EntityHandle Preview::entity_for(std::int32_t node) const noexcept {
    if (node < 0 || static_cast<std::size_t>(node) >= node_entities_.size()) {
        return {};
    }
    return node_entities_[static_cast<std::size_t>(node)];
}

std::int32_t Preview::node_for(EntityHandle entity) const noexcept {
    const auto position = std::ranges::find(node_entities_, entity);
    if (position == node_entities_.end()) {
        return -1;
    }
    return static_cast<std::int32_t>(position - node_entities_.begin());
}

const std::string& Preview::error() const noexcept {
    return error_;
}

bool Preview::built() const noexcept {
    return built_;
}

std::optional<Aabb> Preview::node_bounds(const Document& document,
                                         std::int32_t node) const {
    if (!is_valid_node(document.prefab(), node)) {
        return std::nullopt;
    }
    const PrefabNode& source =
        document.prefab().nodes()[static_cast<std::size_t>(node)];
    const Aabb local = node_local_bounds(*assets_, source);
    return transformed_bounds(global_transform(document.prefab(), node), local);
}

std::optional<Aabb> Preview::document_bounds(const Document& document) const {
    std::optional<Aabb> result;
    for (std::size_t index = 0; index < document.prefab().nodes().size();
         ++index) {
        const std::optional<Aabb> bounds =
            node_bounds(document, static_cast<std::int32_t>(index));
        if (!bounds.has_value()) {
            continue;
        }
        result = result.has_value() ? merge(*result, *bounds) : *bounds;
    }
    return result;
}

} // namespace voxel::editor
