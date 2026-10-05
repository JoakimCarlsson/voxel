#include "preview/bounds.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <exception>
#include <optional>
#include <voxel/component_adapter.hpp>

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

} // namespace voxel::authoring
