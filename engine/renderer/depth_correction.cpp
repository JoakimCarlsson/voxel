#include "renderer/depth_correction.hpp"

namespace voxel {

Mat4 vulkan_depth_correction() noexcept {
    Mat4 correction = identity();
    correction.m[5] = -1.0F;
    correction.m[10] = -0.5F;
    correction.m[14] = 0.5F;
    return correction;
}

} // namespace voxel
