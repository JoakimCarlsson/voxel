#pragma once

#include <cstdint>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/scene.hpp>

namespace voxel {

/** Parameters for spawning debug crates. */
struct CrateSpawn {
    Vec3 base{0.0F, 4.0F, 0.0F};
    float half_extent{0.15F};
    MaterialId material{material_band_first(MaterialType::Wood)};
    std::uint32_t count{1};
};

/**
 * @brief Spawns a vertical stack of dynamic voxel crates starting at the spawn
 * base.
 * @return The rigid body of each crate, bottom first.
 */
std::vector<RigidBodyHandle> spawn_debug_crates(Scene& scene,
                                                const CrateSpawn& spawn);
/**
 * @brief Spawns a pyramid of crates whose bottom row has spawn.count crates.
 * @return The rigid body of each crate.
 */
std::vector<RigidBodyHandle> spawn_debug_crate_pyramid(Scene& scene,
                                                       const CrateSpawn& spawn);
/** @brief Destroys a crate's rigid body; does nothing when the handle is stale.
 */
void destroy_debug_crate(Scene& scene, RigidBodyHandle handle);

} // namespace voxel
