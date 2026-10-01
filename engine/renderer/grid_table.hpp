#pragma once

#include "renderer/render_frame.hpp"
#include "renderer/voxel_constants.hpp"

#include <cstdint>
#include <span>
#include <vector>

namespace voxel {

/** GPU records for a set of grids plus the total voxel word and palette entry
 * counts they occupy. */
struct GridTable {
    std::vector<GridRecord> records;
    std::uint32_t voxel_words{};
    std::uint32_t palette_entries{};
};

/** Log2 of the voxel edge length covered by one bit of the fine occupancy
 * level. */
inline constexpr std::uint32_t occupancy_brick_shift = 2;
/** Log2 of the voxel edge length covered by one bit of the coarse occupancy
 * level. */
inline constexpr std::uint32_t occupancy_block_shift = 4;

/** @brief Number of 32-bit words needed to pack the grid's materials at one
 * byte per voxel. */
[[nodiscard]] std::uint32_t voxel_word_count(const VoxelGrid& grid) noexcept;
/** @brief Number of 32-bit words holding both occupancy levels (bricks then
 * blocks) for grids of the given dimensions. */
[[nodiscard]] std::uint32_t grid_occupancy_words(GridDims dims) noexcept;
/** @brief Total words a grid occupies in the GPU buffer: packed materials
 * followed by occupancy bits. */
[[nodiscard]] std::uint32_t grid_word_count(const VoxelGrid& grid) noexcept;
/**
 * @brief Fills the brick and block occupancy bitmasks from the material array.
 * @param materials Voxel materials in x-fastest order; a nonzero value marks
 * the voxel occupied.
 * @param dims Grid dimensions.
 * @param words Output of exactly grid_occupancy_words(dims) words; cleared
 * first.
 */
void build_grid_occupancy(std::span<const MaterialId> materials, GridDims dims,
                          std::span<std::uint32_t> words) noexcept;
/** @brief Builds one GridRecord per render grid, assigning consecutive voxel
 * word and palette offsets. */
[[nodiscard]] GridTable build_grid_table(std::span<const RenderGrid> grids);

} // namespace voxel
