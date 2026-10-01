#pragma once

#include <optional>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>

namespace voxel::editor {

/** @brief A world-space ray. */
struct PickRay {
    Vec3 origin{};
    Vec3 direction{};
};

/** @brief The node a ray hit and the distance along the ray. */
struct PickResult {
    Guid node{};
    float distance{};

    /** @brief Tells whether a node was hit. */
    [[nodiscard]] bool hit() const noexcept {
        return node.valid();
    }
};

/**
 * @brief Intersects a ray with a transformed box.
 * @param ray Ray to cast.
 * @param transform Local-to-world transform of the box.
 * @param local Box in local space.
 * @return Distance along the ray, or nullopt on a miss; 0 when the origin is
 * inside.
 */
[[nodiscard]] std::optional<float> ray_box_distance(const PickRay& ray,
                                                    const Transform& transform,
                                                    const Aabb& local);

/**
 * @brief Finds the nearest node whose bounds a ray hits.
 * @param registry Component registry used to measure nodes.
 * @param assets Asset library used to measure assets.
 * @param document Document to pick from.
 * @param ray Ray to cast.
 */
[[nodiscard]] PickResult pick_node(const ComponentRegistry& registry,
                                   AssetLibrary& assets,
                                   const EntityDocument& document,
                                   const PickRay& ray);

/**
 * @brief Intersects a ray with a plane.
 * @param ray Ray to cast.
 * @param plane_origin Point on the plane.
 * @param plane_normal Plane normal.
 * @return The point, or nullopt when the ray is parallel to the plane or points
 * away from it.
 */
[[nodiscard]] std::optional<Vec3>
ray_plane_point(const PickRay& ray, Vec3 plane_origin, Vec3 plane_normal);

/**
 * @brief Finds the point on an infinite line that is closest to a ray.
 * @param ray Ray to compare with.
 * @param axis_origin Point on the line.
 * @param axis_direction Unit direction of the line.
 * @return The point; the line origin when the line is parallel to the ray.
 */
[[nodiscard]] Vec3 closest_point_on_axis(const PickRay& ray, Vec3 axis_origin,
                                         Vec3 axis_direction);

} // namespace voxel::editor
