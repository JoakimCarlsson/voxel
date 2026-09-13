#pragma once

#include <cstdint>
#include <optional>
#include <voxel/asset_library.hpp>
#include <voxel/math.hpp>
#include <voxel/prefab.hpp>

namespace voxel::editor {

struct PickRay {
    Vec3 origin{};
    Vec3 direction{};
};

struct PickResult {
    std::int32_t node{-1};
    float distance{};

    [[nodiscard]] bool hit() const noexcept {
        return node >= 0;
    }
};

[[nodiscard]] std::optional<float> ray_box_distance(const PickRay& ray,
                                                    const Transform& transform,
                                                    const Aabb& local);

[[nodiscard]] PickResult pick_node(AssetLibrary& assets, const Prefab& prefab,
                                   const PickRay& ray);

[[nodiscard]] std::optional<Vec3>
ray_plane_point(const PickRay& ray, Vec3 plane_origin, Vec3 plane_normal);

[[nodiscard]] Vec3 closest_point_on_axis(const PickRay& ray, Vec3 axis_origin,
                                         Vec3 axis_direction);

} // namespace voxel::editor
