#pragma once

#include <cstdint>
#include <voxel/scene.hpp>

namespace voxel::bench {

inline constexpr std::uint32_t max_grid_voxels = 250;

void add_camera_and_sun(Scene& scene);

VoxelBodyHandle add_slab(Scene& scene, Vec3 origin, GridDims dims,
                         MaterialType material, VoxelBodyKind kind);

struct ArenaSpec {
    Vec3 corner{};
    std::uint32_t voxels_x{};
    std::uint32_t voxels_z{};
    std::uint32_t floor_thickness{};
    MaterialType floor{};
};

void add_arena(Scene& scene, const ArenaSpec& spec);

VoxelBodyHandle add_masonry_wall(Scene& scene, Vec3 origin, std::uint32_t width,
                                 std::uint32_t height, std::uint32_t depth);

RigidBodyHandle add_projectile(Scene& scene, Vec3 origin,
                               std::uint32_t voxels_across, MaterialType type,
                               Vec3 velocity);

[[nodiscard]] float fraction(std::uint32_t index, float step);

} // namespace voxel::bench
