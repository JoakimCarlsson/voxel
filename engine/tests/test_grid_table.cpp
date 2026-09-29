#include "renderer/grid_table.hpp"
#include "tests/check.hpp"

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
    VOXEL_CHECK(table.voxel_words ==
                grid_word_count(small) + grid_word_count(larger));
    VOXEL_CHECK(table.palette_entries == 512);
    VOXEL_CHECK(table.records[0].voxel_word_offset == 0);
    VOXEL_CHECK(table.records[1].voxel_word_offset == grid_word_count(small));
    VOXEL_CHECK(table.records[0].palette_offset == 0);
    VOXEL_CHECK(table.records[1].palette_offset == 256);
    VOXEL_CHECK(approx(table.records[0].origin, Vec3{1.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(approx(table.records[0].basis_x, Vec3{1.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(table.records[0].basis_y, Vec3{0.0F, 1.0F, 0.0F}));
    VOXEL_CHECK(approx(table.records[0].basis_z, Vec3{0.0F, 0.0F, 1.0F}));

    VoxelGrid turned{GridDims{2, 2, 2}};
    Transform pose{};
    pose.basis = basis_from_quat(
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(90.0F)));
    pose.origin = Vec3{4.0F, 5.0F, 6.0F};
    turned.set_transform(pose);
    const std::vector<RenderGrid> one{
        RenderGrid{VoxelGridHandle{2, 1}, &turned}};
    const GridTable turned_table = build_grid_table(one);
    VOXEL_CHECK(approx(turned_table.records[0].origin, Vec3{4.0F, 5.0F, 6.0F}));
    VOXEL_CHECK(approx(turned_table.records[0].basis_x, pose.basis.x));
    VOXEL_CHECK(approx(turned_table.records[0].basis_z, pose.basis.z));
    VOXEL_CHECK(approx(turned_table.records[0].inverse_x, 1.0F));
    VOXEL_CHECK(approx(turned_table.records[0].inverse_z, 1.0F));

    VoxelGrid scaled{GridDims{2, 2, 2}};
    Transform stretched{};
    stretched.basis = basis_from_rotation_scale(
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(90.0F)),
        Vec3{2.0F, 4.0F, 0.5F});
    scaled.set_transform(stretched);
    const std::vector<RenderGrid> stretched_grids{
        RenderGrid{VoxelGridHandle{3, 1}, &scaled}};
    const GridRecord& record = build_grid_table(stretched_grids).records[0];
    VOXEL_CHECK(approx(record.inverse_x, 0.25F));
    VOXEL_CHECK(approx(record.inverse_y, 0.0625F));
    VOXEL_CHECK(approx(record.inverse_z, 4.0F));
    const Vec3 local{0.75F, -1.5F, 2.0F};
    const Vec3 world = stretched.basis * local;
    const Vec3 back{dot(record.basis_x, world) * record.inverse_x,
                    dot(record.basis_y, world) * record.inverse_y,
                    dot(record.basis_z, world) * record.inverse_z};
    VOXEL_CHECK(approx(back, local, 1e-4F));

    VOXEL_CHECK(sizeof(GridRecord) == 80);
    VOXEL_CHECK(table.records[1].dims[0] == 5 &&
                table.records[1].dims[1] == 1 && table.records[1].dims[2] == 1);

    const GridTable empty = build_grid_table(std::span<const RenderGrid>{});
    VOXEL_CHECK(empty.records.empty() && empty.voxel_words == 0);

    constexpr std::uint32_t many_count = 1000;
    const std::vector<RenderGrid> many(many_count,
                                       RenderGrid{VoxelGridHandle{}, &small});
    const GridTable many_table = build_grid_table(many);
    VOXEL_CHECK(many_table.records.size() == many_count);
    VOXEL_CHECK(many_table.voxel_words == many_count * grid_word_count(small));
    VOXEL_CHECK(many_table.palette_entries == many_count * 256);
    VOXEL_CHECK(many_table.records[many_count - 1].voxel_word_offset ==
                (many_count - 1) * grid_word_count(small));
    VOXEL_CHECK(many_table.records[many_count - 1].palette_offset ==
                (many_count - 1) * 256);
}

} // namespace voxel::test
