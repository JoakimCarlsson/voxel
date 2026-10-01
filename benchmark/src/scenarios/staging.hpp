#pragma once

#include <cstdint>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel::bench {

inline constexpr std::uint32_t max_grid_voxels = 250;

/**
 * Creates and selects a camera and a sun.
 * @return The sun.
 */
DirectionalLightHandle add_camera_and_sun(Scene& scene);

/**
 * Adds a solid box of one material as a voxel body of the given kind.
 */
VoxelBodyHandle add_slab(Scene& scene, Vec3 origin, GridDims dims,
                         MaterialType material, VoxelBodyKind kind);

/** The floor and size of an arena. */
struct ArenaSpec {
    Vec3 corner{};
    std::uint32_t voxels_x{};
    std::uint32_t voxels_z{};
    std::uint32_t floor_thickness{};
    MaterialType floor{};
};

/**
 * Adds a static floor below the corner and an unbreakable rim around it.
 */
void add_arena(Scene& scene, const ArenaSpec& spec);

/** Adds a static plaster wall with courses of staggered bricks. */
VoxelBodyHandle add_masonry_wall(Scene& scene, Vec3 origin, std::uint32_t width,
                                 std::uint32_t height, std::uint32_t depth);

/**
 * Adds a dynamic cube of a material with no restitution and a starting
 * velocity.
 * @param voxels_across The cube side in voxels.
 */
RigidBodyHandle add_projectile(Scene& scene, Vec3 origin,
                               std::uint32_t voxels_across, MaterialType type,
                               Vec3 velocity);

/**
 * Returns the cells of a square lattice ordered from its centre outward.
 */
[[nodiscard]] std::vector<std::uint32_t> centre_out_order(std::uint32_t side);

/** Adds a static concrete tile at a corner. */
void add_ground_tile(Scene& scene, Vec3 corner);

/**
 * Adds a static brick building with a concrete roof and glass windows on its
 * front and back.
 */
VoxelBodyHandle add_building(Scene& scene, Vec3 origin, std::uint32_t width,
                             std::uint32_t height, std::uint32_t depth);

/**
 * Returns the fractional part of index times step, a low discrepancy sequence.
 */
[[nodiscard]] float fraction(std::uint32_t index, float step);

} // namespace voxel::bench
