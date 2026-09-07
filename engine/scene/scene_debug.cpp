#include "scene/scene_debug.hpp"

#include "core/debug_lines.hpp"

#include <algorithm>
#include <cmath>

namespace voxel {

namespace {

constexpr MaterialId crate_material = 1;

[[nodiscard]] std::uint32_t voxels_across(float half_extent) noexcept {
    const float span = 2.0F * half_extent / VoxelGrid::voxel_size_meters;
    const auto count = static_cast<std::uint32_t>(std::lround(span));
    return std::clamp(count, 1U, VoxelGrid::max_dim);
}

[[nodiscard]] RigidBodyHandle
create_crate(Scene& scene, const CrateSpawn& spawn, Vec3 position) {
    const std::uint32_t voxels = voxels_across(spawn.half_extent);
    Transform transform{};
    transform.origin = position;
    const VoxelBodyHandle voxel_body = scene.create_voxel_body(
        VoxelBodyConfig{GridDims{voxels, voxels, voxels}, transform,
                        VoxelBodyKind::Dynamic, -1});
    const VoxelGridHandle grid_handle = scene.voxel_body_grid(voxel_body);
    VoxelGrid& grid = scene.voxel_grid(grid_handle);
    const RigidBodyHandle handle = scene.voxel_body_rigid_body(voxel_body);
    grid.set_material(crate_material,
                      Material{hue_color(handle.index), spawn.density,
                               spawn.strength, 0.6F, 0.0F,
                               spawn.rolling_resistance});
    grid.fill(VoxelBox{VoxelCoord{0, 0, 0},
                       VoxelCoord{voxels - 1, voxels - 1, voxels - 1}},
              crate_material);
    return handle;
}

} // namespace

std::vector<RigidBodyHandle> spawn_debug_crates(Scene& scene,
                                                const CrateSpawn& spawn) {
    const std::uint32_t voxels = voxels_across(spawn.half_extent);
    const float size =
        static_cast<float>(voxels) * VoxelGrid::voxel_size_meters;
    std::vector<RigidBodyHandle> handles;
    handles.reserve(spawn.count);
    for (std::uint32_t i = 0; i < spawn.count; ++i) {
        const Vec3 offset{0.0F, static_cast<float>(i) * (size + spawn.spacing),
                          0.0F};
        handles.push_back(create_crate(scene, spawn, spawn.center + offset));
    }
    return handles;
}

std::vector<RigidBodyHandle>
spawn_debug_crate_pyramid(Scene& scene, const CrateSpawn& spawn) {
    const std::uint32_t voxels = voxels_across(spawn.half_extent);
    const float size =
        static_cast<float>(voxels) * VoxelGrid::voxel_size_meters;
    const float pitch = size + spawn.spacing;
    const auto base = static_cast<int>(spawn.count);
    std::vector<RigidBodyHandle> handles;
    handles.reserve(static_cast<std::size_t>(base) *
                    static_cast<std::size_t>(base + 1) / 2);
    for (int row = 0; row < base; ++row) {
        const float y = spawn.center.y + static_cast<float>(row) * pitch;
        const float start =
            spawn.center.x - 0.5F * static_cast<float>(base - row - 1) * pitch;
        for (int column = 0; column < base - row; ++column) {
            const Vec3 position{start + static_cast<float>(column) * pitch, y,
                                spawn.center.z};
            handles.push_back(create_crate(scene, spawn, position));
        }
    }
    return handles;
}

void destroy_debug_crate(Scene& scene, RigidBodyHandle handle) {
    if (!scene.has_rigid_body(handle)) {
        return;
    }
    scene.destroy_rigid_body(handle);
}

} // namespace voxel
