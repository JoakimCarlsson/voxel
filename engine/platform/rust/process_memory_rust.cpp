#include "platform/process_memory.hpp"
#include "platform/rust/platform_bridge.hpp"

namespace voxel {

std::uint64_t resident_memory_bytes() noexcept {
    return voxel_platform_resident_bytes();
}

} // namespace voxel
