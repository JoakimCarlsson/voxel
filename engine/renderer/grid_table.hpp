#pragma once

#include "renderer/render_frame.hpp"
#include "renderer/voxel_constants.hpp"

#include <cstdint>
#include <span>
#include <vector>

namespace voxel {

struct GridTable {
    std::vector<GridRecord> records;
    std::uint32_t voxel_words{};
    std::uint32_t palette_entries{};
};

[[nodiscard]] std::uint32_t voxel_word_count(const VoxelGrid& grid) noexcept;
[[nodiscard]] GridTable build_grid_table(std::span<const RenderGrid> grids);

} // namespace voxel
