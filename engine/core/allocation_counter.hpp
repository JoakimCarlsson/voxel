#pragma once

#include <cstdint>

namespace voxel {

/** Running totals of global heap allocations. */
struct AllocationTotals {
    std::uint64_t allocations{};
    std::uint64_t bytes{};
};

/**
 * @brief Reports whether the global allocation hooks are active.
 * @return False under AddressSanitizer, where the hooks are not installed.
 */
[[nodiscard]] bool counting_allocations() noexcept;
/**
 * @brief Reads the allocation count and bytes requested since process start.
 * @return The current totals; both are zero when counting is inactive.
 */
[[nodiscard]] AllocationTotals allocation_totals() noexcept;

} // namespace voxel
