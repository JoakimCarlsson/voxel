#pragma once

#include <cstdint>

namespace voxel {

struct AllocationTotals {
    std::uint64_t allocations{};
    std::uint64_t bytes{};
};

[[nodiscard]] bool counting_allocations() noexcept;
[[nodiscard]] AllocationTotals allocation_totals() noexcept;

} // namespace voxel
