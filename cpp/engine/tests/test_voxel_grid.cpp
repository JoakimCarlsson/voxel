#include "tests/check.hpp"

#include <stdexcept>
#include <vector>
#include <voxel/voxel_grid.hpp>

namespace voxel::test {

void test_voxel_grid() {
    VoxelGrid grid{GridDims{4, 3, 2}, Vec3{1.0F, 2.0F, 3.0F}};
    VOXEL_CHECK(grid.dims().x == 4 && grid.dims().y == 3 && grid.dims().z == 2);
    VOXEL_CHECK(approx(grid.origin().y, 2.0F));
    VOXEL_CHECK(grid.materials().size() == 24);
    VOXEL_CHECK(grid.palette().size() == VoxelGrid::palette_size);
    VOXEL_CHECK(grid.version() == 1);
    bool palette_matches_bands = true;
    for (std::size_t id = 0; id < VoxelGrid::palette_size; ++id) {
        const Material expected = default_material(static_cast<MaterialId>(id));
        const Material& actual = grid.palette()[id];
        palette_matches_bands = palette_matches_bands &&
                                approx(actual.density, expected.density) &&
                                approx(actual.friction, expected.friction) &&
                                approx(actual.roughness, expected.roughness) &&
                                approx(actual.metallic, expected.metallic) &&
                                actual.strength == expected.strength;
    }
    VOXEL_CHECK(palette_matches_bands);
    VOXEL_CHECK(grid.contains(VoxelCoord{3, 2, 1}));
    VOXEL_CHECK(!grid.contains(VoxelCoord{4, 0, 0}));
    VOXEL_CHECK(!grid.contains(VoxelCoord{0, 3, 0}));
    VOXEL_CHECK(!grid.contains(VoxelCoord{0, 0, 2}));

    grid.set(VoxelCoord{1, 2, 1}, 7);
    VOXEL_CHECK(grid.version() == 2);
    VOXEL_CHECK(grid.at(VoxelCoord{1, 2, 1}) == 7);
    VOXEL_CHECK(grid.materials()[1 + 4 * (2 + 3 * 1)] == 7);
    VOXEL_CHECK(grid.at(VoxelCoord{0, 0, 0}) == 0);

    grid.fill(VoxelBox{VoxelCoord{0, 0, 0}, VoxelCoord{3, 0, 1}}, 2);
    VOXEL_CHECK(grid.version() == 3);
    VOXEL_CHECK(grid.at(VoxelCoord{3, 0, 1}) == 2);
    VOXEL_CHECK(grid.at(VoxelCoord{0, 1, 0}) == 0);

    grid.set_material(2, Material{Color{0.5F, 0.25F, 1.0F}});
    VOXEL_CHECK(grid.version() == 4);
    VOXEL_CHECK(approx(grid.material(2).color.g, 0.25F));
    VOXEL_CHECK(approx(grid.palette()[2].color.b, 1.0F));

    const std::uint64_t content_version = grid.version();
    const std::uint64_t moved_version = grid.transform_version();
    grid.set_origin(Vec3{});
    VOXEL_CHECK(grid.version() == content_version);
    VOXEL_CHECK(grid.transform_version() > moved_version);
    grid.set_origin(Vec3{});
    VOXEL_CHECK(grid.transform_version() == moved_version + 1);
    Transform rotated{};
    rotated.basis = basis_from_quat(
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(90.0F)));
    rotated.origin = Vec3{1.0F, 0.0F, 0.0F};
    grid.set_transform(rotated);
    VOXEL_CHECK(grid.transform() == rotated);
    VOXEL_CHECK(approx(grid.origin(), Vec3{1.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(grid.transform_version() == moved_version + 2);
    VOXEL_CHECK(grid.version() == content_version);
    grid.set_origin(Vec3{});
    VOXEL_CHECK(grid.version() == content_version);
    VOXEL_CHECK(approx(grid.origin(), Vec3{}));

    VOXEL_CHECK(throws<std::out_of_range>(
        [&grid] { static_cast<void>(grid.at(VoxelCoord{4, 0, 0})); }));
    VOXEL_CHECK(throws<std::out_of_range>(
        [&grid] { grid.set(VoxelCoord{0, 0, 2}, 1); }));
    VOXEL_CHECK(throws<std::out_of_range>([&grid] {
        grid.fill(VoxelBox{VoxelCoord{0, 0, 0}, VoxelCoord{9, 0, 0}}, 1);
    }));
    VOXEL_CHECK(throws<std::invalid_argument>([&grid] {
        grid.fill(VoxelBox{VoxelCoord{2, 0, 0}, VoxelCoord{1, 0, 0}}, 1);
    }));
    VOXEL_CHECK(throws<std::invalid_argument>(
        [] { const VoxelGrid bad{GridDims{0, 1, 1}}; }));
    VOXEL_CHECK(throws<std::invalid_argument>(
        [] { const VoxelGrid bad{GridDims{1, 257, 1}}; }));
    VOXEL_CHECK(grid.version() == content_version);

    const std::vector<MaterialId> cells(grid.materials().size(), MaterialId{7});
    grid.set_cells(cells);
    VOXEL_CHECK(grid.version() == content_version + 1);
    VOXEL_CHECK(grid.at(VoxelCoord{0, 0, 0}) == 7);
    VOXEL_CHECK(grid.at(VoxelCoord{3, 2, 1}) == 7);

    std::vector<Material> replacement(VoxelGrid::palette_size);
    replacement[7].color = Color{0.25F, 0.5F, 0.75F};
    grid.set_palette(replacement);
    VOXEL_CHECK(grid.version() == content_version + 2);
    VOXEL_CHECK(approx(grid.material(7).color.r, 0.25F));
    VOXEL_CHECK(approx(grid.material(7).color.b, 0.75F));

    VOXEL_CHECK(throws<std::invalid_argument>([&grid] {
        const std::vector<MaterialId> wrong(grid.materials().size() + 1);
        grid.set_cells(wrong);
    }));
    VOXEL_CHECK(throws<std::invalid_argument>([&grid] {
        const std::vector<Material> wrong(VoxelGrid::palette_size - 1);
        grid.set_palette(wrong);
    }));
    VOXEL_CHECK(grid.version() == content_version + 2);
}

} // namespace voxel::test
