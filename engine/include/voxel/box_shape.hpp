#pragma once

#include <cstdint>
#include <voxel/math.hpp>
#include <voxel/physics_material.hpp>

namespace voxel {

struct BoxShape {
    Vec3 half_extents{0.5F, 0.5F, 0.5F};
    Transform transform{};
    PhysicsMaterial material{};
};

using ShapeIndex = std::uint32_t;

inline constexpr float min_box_half_extent = 0.001F;

} // namespace voxel
