#include "viewport/picking.hpp"

#include "app/authoring.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>

namespace voxel::editor {
namespace {

constexpr float parallel_epsilon = 1e-6F;

/**
 * @brief Returns one component of a vector.
 * @param value Vector to read.
 * @param axis 0 for x, 1 for y, anything else for z.
 */
[[nodiscard]] float component(Vec3 value, int axis) noexcept {
    if (axis == 0) {
        return value.x;
    }
    if (axis == 1) {
        return value.y;
    }
    return value.z;
}

} // namespace

std::optional<float> ray_box_distance(const PickRay& ray,
                                      const Transform& transform,
                                      const Aabb& local) {
    const Basis inverse_basis = inverse(transform.basis);
    const Vec3 origin = inverse_basis * (ray.origin - transform.origin);
    const Vec3 direction = inverse_basis * ray.direction;

    float near_hit = 0.0F;
    float far_hit = std::numeric_limits<float>::max();
    for (int axis = 0; axis < 3; ++axis) {
        const float slope = component(direction, axis);
        const float start = component(origin, axis);
        const float low = component(local.min, axis);
        const float high = component(local.max, axis);
        if (std::fabs(slope) < parallel_epsilon) {
            if (start < low || start > high) {
                return std::nullopt;
            }
            continue;
        }
        float entry = (low - start) / slope;
        float exit = (high - start) / slope;
        if (entry > exit) {
            std::swap(entry, exit);
        }
        near_hit = std::max(near_hit, entry);
        far_hit = std::min(far_hit, exit);
        if (near_hit > far_hit) {
            return std::nullopt;
        }
    }
    return near_hit;
}

PickResult pick_node(const ComponentRegistry& registry, AssetLibrary& assets,
                     const EntityDocument& document, const PickRay& ray) {
    PickResult best{};
    best.distance = std::numeric_limits<float>::max();
    for (const NodeRef& node : node_order(document)) {
        const Aabb local =
            node_local_bounds(registry, assets, document, node.id);
        const Transform global = node_global_transform(document, node.id);
        const std::optional<float> distance =
            ray_box_distance(ray, global, local);
        if (!distance.has_value() || *distance >= best.distance) {
            continue;
        }
        best.node = node.id;
        best.distance = *distance;
    }
    if (!best.hit()) {
        best.distance = 0.0F;
    }
    return best;
}

std::optional<Vec3> ray_plane_point(const PickRay& ray, Vec3 plane_origin,
                                    Vec3 plane_normal) {
    const float denominator = dot(ray.direction, plane_normal);
    if (std::fabs(denominator) < parallel_epsilon) {
        return std::nullopt;
    }
    const float travel =
        dot(plane_origin - ray.origin, plane_normal) / denominator;
    if (travel < 0.0F) {
        return std::nullopt;
    }
    return ray.origin + (ray.direction * travel);
}

Vec3 closest_point_on_axis(const PickRay& ray, Vec3 axis_origin,
                           Vec3 axis_direction) {
    const Vec3 between = axis_origin - ray.origin;
    const float axis_dot_ray = dot(axis_direction, ray.direction);
    const float denominator = 1.0F - (axis_dot_ray * axis_dot_ray);
    if (std::fabs(denominator) < parallel_epsilon) {
        return axis_origin;
    }
    const float along = ((axis_dot_ray * dot(between, ray.direction)) -
                         dot(between, axis_direction)) /
                        denominator;
    return axis_origin + (axis_direction * along);
}

} // namespace voxel::editor
