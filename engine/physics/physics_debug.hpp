#pragma once

#include "core/debug_lines.hpp"

#include <voxel/physics_world.hpp>

namespace voxel {

void build_physics_debug_lines(const PhysicsWorld& world, DebugLines& lines);

} // namespace voxel
