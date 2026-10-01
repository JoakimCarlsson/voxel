#include "renderer/grid_table.hpp"

#include <algorithm>

namespace voxel {

std::uint32_t voxel_word_count(const VoxelGrid& grid) noexcept {
    const std::size_t count = grid.materials().size();
    return static_cast<std::uint32_t>((count + 3) / 4);
}

namespace {

/** @brief Number of cells of size 2^shift needed to cover the given voxel
 * count. */
[[nodiscard]] std::uint32_t cells_along(std::uint32_t voxels,
                                        std::uint32_t shift) noexcept {
    return (voxels + (1U << shift) - 1) >> shift;
}

/** @brief Number of 32-bit words needed to hold the given number of bits. */
[[nodiscard]] std::uint32_t bit_words(std::uint64_t bits) noexcept {
    return static_cast<std::uint32_t>((bits + 31) / 32);
}

/** @brief Total cell count of one occupancy level for the given grid
 * dimensions. */
[[nodiscard]] std::uint64_t level_bits(GridDims dims,
                                       std::uint32_t shift) noexcept {
    return static_cast<std::uint64_t>(cells_along(dims.x, shift)) *
           cells_along(dims.y, shift) * cells_along(dims.z, shift);
}

/** @brief Reciprocal of the column's squared length, or zero for a degenerate
 * column. */
[[nodiscard]] float inverse_column(Vec3 column) noexcept {
    const float square = dot(column, column);
    return square > 0.0F ? 1.0F / square : 0.0F;
}

} // namespace

std::uint32_t grid_occupancy_words(GridDims dims) noexcept {
    return bit_words(level_bits(dims, occupancy_brick_shift)) +
           bit_words(level_bits(dims, occupancy_block_shift));
}

std::uint32_t grid_word_count(const VoxelGrid& grid) noexcept {
    return voxel_word_count(grid) + grid_occupancy_words(grid.dims());
}

void build_grid_occupancy(std::span<const MaterialId> materials, GridDims dims,
                          std::span<std::uint32_t> words) noexcept {
    std::ranges::fill(words, 0U);
    const std::uint32_t brick_words =
        bit_words(level_bits(dims, occupancy_brick_shift));
    const std::span<std::uint32_t> bricks = words.first(brick_words);
    const std::span<std::uint32_t> blocks = words.subspan(brick_words);
    const std::uint32_t brick_x = cells_along(dims.x, occupancy_brick_shift);
    const std::uint32_t brick_y = cells_along(dims.y, occupancy_brick_shift);
    const std::uint32_t block_x = cells_along(dims.x, occupancy_block_shift);
    const std::uint32_t block_y = cells_along(dims.y, occupancy_block_shift);
    const auto set_bit = [](std::span<std::uint32_t> level, std::uint64_t bit) {
        level[bit >> 5] |= 1U << (bit & 31U);
    };
    for (std::uint32_t z = 0; z < dims.z; ++z) {
        for (std::uint32_t y = 0; y < dims.y; ++y) {
            const MaterialId* row =
                materials.data() +
                (static_cast<std::size_t>(z) * dims.y + y) * dims.x;
            const std::uint64_t brick_row =
                (static_cast<std::uint64_t>(z >> occupancy_brick_shift) *
                     brick_y +
                 (y >> occupancy_brick_shift)) *
                brick_x;
            const std::uint64_t block_row =
                (static_cast<std::uint64_t>(z >> occupancy_block_shift) *
                     block_y +
                 (y >> occupancy_block_shift)) *
                block_x;
            for (std::uint32_t x = 0; x < dims.x; ++x) {
                if (row[x] != 0) {
                    set_bit(bricks, brick_row + (x >> occupancy_brick_shift));
                    set_bit(blocks, block_row + (x >> occupancy_block_shift));
                }
            }
        }
    }
}

GridTable build_grid_table(std::span<const RenderGrid> grids) {
    GridTable table{};
    table.records.reserve(grids.size());
    for (const RenderGrid& render_grid : grids) {
        const VoxelGrid& grid = *render_grid.grid;
        const GridDims dims = grid.dims();
        GridRecord record{};
        record.origin = grid.origin();
        record.basis_x = grid.transform().basis.x;
        record.basis_y = grid.transform().basis.y;
        record.basis_z = grid.transform().basis.z;
        record.inverse_x = inverse_column(record.basis_x);
        record.inverse_y = inverse_column(record.basis_y);
        record.inverse_z = inverse_column(record.basis_z);
        record.voxel_word_offset = table.voxel_words;
        record.dims = {dims.x, dims.y, dims.z};
        record.palette_offset = table.palette_entries;
        table.records.push_back(record);
        table.voxel_words += grid_word_count(grid);
        table.palette_entries +=
            static_cast<std::uint32_t>(VoxelGrid::palette_size);
    }
    return table;
}

} // namespace voxel
