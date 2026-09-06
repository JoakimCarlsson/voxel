#include "renderer/grid_table.hpp"
#include "tests/check.hpp"

#include <stdexcept>
#include <vector>

namespace voxel::test {

void test_grid_table() {
    const VoxelGrid small{GridDims{3, 1, 1}, Vec3{1.0F, 2.0F, 3.0F}};
    const VoxelGrid larger{GridDims{5, 1, 1}};
    VOXEL_CHECK(voxel_word_count(small) == 1);
    VOXEL_CHECK(voxel_word_count(larger) == 2);

    const std::vector<RenderGrid> grids{
        RenderGrid{VoxelGridHandle{0, 1}, &small},
        RenderGrid{VoxelGridHandle{1, 1}, &larger}};
    const GridTable table = build_grid_table(grids);
    VOXEL_CHECK(table.records.size() == 2);
    VOXEL_CHECK(table.voxel_words == 3);
    VOXEL_CHECK(table.palette_entries == 512);
    VOXEL_CHECK(table.records[0].voxel_word_offset == 0);
    VOXEL_CHECK(table.records[1].voxel_word_offset == 1);
    VOXEL_CHECK(table.records[0].palette_offset == 0);
    VOXEL_CHECK(table.records[1].palette_offset == 256);
    VOXEL_CHECK(approx(table.records[0].origin, Vec3{1.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(table.records[1].dims[0] == 5 &&
                table.records[1].dims[1] == 1 && table.records[1].dims[2] == 1);

    const GridTable empty = build_grid_table(std::span<const RenderGrid>{});
    VOXEL_CHECK(empty.records.empty() && empty.voxel_words == 0);

    const std::vector<RenderGrid> too_many(
        max_grids + 1, RenderGrid{VoxelGridHandle{}, &small});
    VOXEL_CHECK(throws<std::invalid_argument>(
        [&too_many] { static_cast<void>(build_grid_table(too_many)); }));
}

} // namespace voxel::test
