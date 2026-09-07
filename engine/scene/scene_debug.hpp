#pragma once

#include <cstdint>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/scene.hpp>

namespace voxel {

struct CrateSpawn {
    Vec3 center{0.0F, 4.0F, 0.0F};
    float half_extent{0.15F};
    float spacing{0.05F};
    float density{600.0F};
    float strength{250000.0F};
    float rolling_resistance{0.0F};
    std::uint32_t count{1};
};

std::vector<RigidBodyHandle> spawn_debug_crates(Scene& scene,
                                                const CrateSpawn& spawn);
std::vector<RigidBodyHandle> spawn_debug_crate_pyramid(Scene& scene,
                                                       const CrateSpawn& spawn);
void destroy_debug_crate(Scene& scene, RigidBodyHandle handle);

} // namespace voxel
