#pragma once

#include <cstdint>

namespace voxel {

/**
 * @brief Reports the resident memory of the current process.
 * @return Bytes in physical memory, or 0 if unavailable.
 */
[[nodiscard]] std::uint64_t resident_memory_bytes() noexcept;

} // namespace voxel
