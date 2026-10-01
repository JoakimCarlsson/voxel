#pragma once

#include <voxel/math.hpp>

namespace voxel {

/**
 * @brief Matrix that converts an OpenGL-style clip space projection to Vulkan.
 * Flips Y and remaps depth from [-1, 1] to [0, 1].
 */
[[nodiscard]] Mat4 vulkan_depth_correction() noexcept;

} // namespace voxel
