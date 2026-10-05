#pragma once

#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>

namespace voxel::authoring {

/**
 * @brief Converts a rotation basis to Euler angles in degrees.
 * @param basis Rotation basis.
 * @return Euler angles in degrees as x, y, z.
 */
[[nodiscard]] Vec3 euler_degrees_from_basis(const Basis& basis) noexcept;
/**
 * @brief Converts Euler angles to a rotation basis, applying x, then y, then z.
 * @param euler Angles in degrees as x, y, z.
 */
[[nodiscard]] Basis basis_from_euler_degrees(Vec3 euler) noexcept;

/** @brief Returns the small cube shown for nodes that have no geometry. */
[[nodiscard]] Aabb marker_bounds() noexcept;
/**
 * @brief Returns the world-space box enclosing a local box after a transform.
 * @param transform Transform from local to world space.
 * @param local Box in local space.
 */
[[nodiscard]] Aabb transformed_bounds(const Transform& transform,
                                      const Aabb& local) noexcept;

/**
 * @brief Returns the merged local bounds of an entity's components, or the
 * marker box when none has extent.
 * @param registry Component registry providing adapters.
 * @param assets Asset library used to measure assets.
 * @param entity Entity to measure.
 */
[[nodiscard]] Aabb entity_local_bounds(const ComponentRegistry& registry,
                                       AssetLibrary& assets,
                                       const EntityRecord& entity);
/**
 * @brief Returns the local bounds of an entity or the prefab behind an
 * instance, or the marker box for unknown nodes.
 * @param registry Component registry providing adapters.
 * @param assets Asset library used to measure assets.
 * @param document Document holding the node.
 * @param node Node to measure.
 */
[[nodiscard]] Aabb node_local_bounds(const ComponentRegistry& registry,
                                     AssetLibrary& assets,
                                     const EntityDocument& document, Guid node);
/**
 * @brief Returns the bounds of a node and all its descendants in the node's own
 * local space.
 * @param registry Component registry providing adapters.
 * @param assets Asset library used to measure assets.
 * @param document Document holding the node.
 * @param node Subtree root.
 */
[[nodiscard]] Aabb node_subtree_local_bounds(const ComponentRegistry& registry,
                                             AssetLibrary& assets,
                                             const EntityDocument& document,
                                             Guid node);
/**
 * @brief Returns the world-space centre of a node's subtree bounds, or the
 * origin for unknown nodes.
 * @param registry Component registry providing adapters.
 * @param assets Asset library used to measure assets.
 * @param document Document holding the node.
 * @param node Node to measure.
 */
[[nodiscard]] Vec3 node_pivot(const ComponentRegistry& registry,
                              AssetLibrary& assets,
                              const EntityDocument& document, Guid node);

} // namespace voxel::authoring
