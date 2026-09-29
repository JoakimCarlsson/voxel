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

inline constexpr std::uint32_t occupancy_brick_shift = 2;
inline constexpr std::uint32_t occupancy_block_shift = 4;

[[nodiscard]] std::uint32_t voxel_word_count(const VoxelGrid& grid) noexcept;
[[nodiscard]] std::uint32_t grid_occupancy_words(GridDims dims) noexcept;
[[nodiscard]] std::uint32_t grid_word_count(const VoxelGrid& grid) noexcept;
void build_grid_occupancy(std::span<const MaterialId> materials, GridDims dims,
                          std::span<std::uint32_t> words) noexcept;
[[nodiscard]] GridTable build_grid_table(std::span<const RenderGrid> grids);

} // namespace voxel
