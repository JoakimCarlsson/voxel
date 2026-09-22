#include "renderer/grid_table.hpp"

namespace voxel {

std::uint32_t voxel_word_count(const VoxelGrid& grid) noexcept {
    const std::size_t count = grid.materials().size();
    return static_cast<std::uint32_t>((count + 3) / 4);
}

namespace {

[[nodiscard]] float inverse_column(Vec3 column) noexcept {
    const float square = dot(column, column);
    return square > 0.0F ? 1.0F / square : 0.0F;
}

} // namespace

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
        table.voxel_words += voxel_word_count(grid);
        table.palette_entries +=
            static_cast<std::uint32_t>(VoxelGrid::palette_size);
    }
    return table;
}

} // namespace voxel
