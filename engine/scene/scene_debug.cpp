#include <algorithm>
#include <cmath>
#include <voxel/scene_debug.hpp>

namespace voxel {

namespace {

/**
 * @brief Counts the voxels spanned by a crate of the given half extent, clamped
 * to the grid limits.
 * @param half_extent Half the crate edge length in meters.
 * @return Voxel count along one edge.
 */
[[nodiscard]] std::uint32_t voxels_across(float half_extent) noexcept {
    const float span = 2.0F * half_extent / VoxelGrid::voxel_size_meters;
    const auto count = static_cast<std::uint32_t>(std::lround(span));
    return std::clamp(count, 1U, VoxelGrid::max_dim);
}

/**
 * @brief Returns the edge length of a spawned crate in meters.
 * @param spawn Crate spawn parameters.
 */
[[nodiscard]] float crate_size(const CrateSpawn& spawn) noexcept {
    return static_cast<float>(voxels_across(spawn.half_extent)) *
           VoxelGrid::voxel_size_meters;
}

/**
 * @brief Returns the vertical distance between stacked crates, one voxel of gap
 * included.
 * @param spawn Crate spawn parameters.
 */
[[nodiscard]] float crate_pitch(const CrateSpawn& spawn) noexcept {
    return crate_size(spawn) + VoxelGrid::voxel_size_meters;
}

[[nodiscard]] RigidBodyHandle
/**
 * @brief Creates one dynamic voxel crate filled with the spawn material.
 * @param scene Scene that receives the body.
 * @param spawn Crate spawn parameters.
 * @param anchor Bottom-center position of the crate.
 * @return Rigid body of the new crate.
 */
create_crate(Scene& scene, const CrateSpawn& spawn, Vec3 anchor) {
    const std::uint32_t voxels = voxels_across(spawn.half_extent);
    const float half = 0.5F * crate_size(spawn);
    Transform transform{};
    transform.origin = anchor - Vec3{half, 0.0F, half};
    const VoxelBodyHandle voxel_body = scene.create_voxel_body(
        VoxelBodyConfig{GridDims{voxels, voxels, voxels}, transform,
                        VoxelBodyKind::Dynamic, -1});
    const VoxelGridHandle grid_handle = scene.voxel_body_grid(voxel_body);
    VoxelGrid& grid = scene.voxel_grid(grid_handle);
    const RigidBodyHandle handle = scene.voxel_body_rigid_body(voxel_body);
    grid.set_material(spawn.material, default_material(spawn.material));
    grid.fill(VoxelBox{VoxelCoord{0, 0, 0},
                       VoxelCoord{voxels - 1, voxels - 1, voxels - 1}},
              spawn.material);
    return handle;
}

} // namespace

std::vector<RigidBodyHandle> spawn_debug_crates(Scene& scene,
                                                const CrateSpawn& spawn) {
    const float pitch = crate_pitch(spawn);
    std::vector<RigidBodyHandle> handles;
    handles.reserve(spawn.count);
    for (std::uint32_t i = 0; i < spawn.count; ++i) {
        const Vec3 offset{0.0F, static_cast<float>(i) * pitch, 0.0F};
        handles.push_back(create_crate(scene, spawn, spawn.base + offset));
    }
    return handles;
}

std::vector<RigidBodyHandle>
spawn_debug_crate_pyramid(Scene& scene, const CrateSpawn& spawn) {
    const float pitch = crate_pitch(spawn);
    const auto base = static_cast<int>(spawn.count);
    std::vector<RigidBodyHandle> handles;
    handles.reserve(static_cast<std::size_t>(base) *
                    static_cast<std::size_t>(base + 1) / 2);
    for (int row = 0; row < base; ++row) {
        const float y = spawn.base.y + static_cast<float>(row) * pitch;
        const float start =
            spawn.base.x - 0.5F * static_cast<float>(base - row - 1) * pitch;
        for (int column = 0; column < base - row; ++column) {
            const Vec3 position{start + static_cast<float>(column) * pitch, y,
                                spawn.base.z};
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
