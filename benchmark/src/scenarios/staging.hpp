#pragma once

#include <cstdint>
#include <voxel/scene.hpp>

namespace voxel::bench {

inline constexpr std::uint32_t max_grid_voxels = 250;

void add_camera_and_sun(Scene& scene);

VoxelBodyHandle add_slab(Scene& scene, Vec3 origin, GridDims dims,
                         MaterialType material, VoxelBodyKind kind);

VoxelBodyHandle add_masonry_wall(Scene& scene, Vec3 origin, std::uint32_t width,
                                 std::uint32_t height, std::uint32_t depth);

RigidBodyHandle add_projectile(Scene& scene, Vec3 origin,
                               std::uint32_t voxels_across, MaterialType type,
                               Vec3 velocity);

[[nodiscard]] float fraction(std::uint32_t index, float step);

} // namespace voxel::bench
