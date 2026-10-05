#include "renderer/depth_correction.hpp"

#include "core/math_bridge.hpp"

namespace voxel {

Mat4 vulkan_depth_correction() noexcept {
    Mat4 correction{};
    voxel_projection_vulkan_depth_correction(correction.m.data());
    return correction;
}

} // namespace voxel
