#include "tests/check.hpp"
#include "tests/vox_bytes.hpp"

#include <array>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <voxel/vox_model.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] Bytes single_model_file() {
    Bytes children;
    put_size(children, GridDims{2, 3, 4});
    put_voxels(children, std::vector<VoxCell>{VoxCell{1, 0, 0, 9}});
    put_palette_ramp(children);
    return wrap(FileSpec{}, children);
}

} // namespace

void test_vox_model() {
    const VoxModel single = read_vox_model(single_model_file());
    VOXEL_CHECK(single.objects().size() == 1);
    VOXEL_CHECK(single.placements().size() == 1);

    const VoxObject& object = single.objects().front();
    VOXEL_CHECK(object.dims.x == 2 && object.dims.y == 4 && object.dims.z == 3);
    VOXEL_CHECK(object.cells.size() == 24);
    VOXEL_CHECK(object.cells[17] == 9);
    std::size_t painted = 0;
    for (const MaterialId cell : object.cells) {
        painted += cell != 0 ? 1 : 0;
    }
    VOXEL_CHECK(painted == 1);

    VOXEL_CHECK(approx(single.palette()[1].color.r, 0.0F));
    VOXEL_CHECK(approx(single.palette()[9].color.r, 0.0024282F));
    VOXEL_CHECK(approx(single.palette()[201].color.r, 0.577580F));
    VOXEL_CHECK(approx(single.palette()[9].color.g, 0.0F));
    VOXEL_CHECK(approx(single.palette()[9].density,
                       material_preset(MaterialType::Foliage).density));
    VOXEL_CHECK(approx(single.palette()[137].density,
                       material_preset(MaterialType::Concrete).density));
    VOXEL_CHECK(
        approx(single.palette()[0].color.r, default_material(0).color.r));

    const Transform pose = single.placements().front().transform;
    VOXEL_CHECK(approx(determinant(pose.basis), 1.0F));

    Bytes children;
    put_size(children, GridDims{2, 2, 2});
    put_voxels(children, std::vector<VoxCell>{VoxCell{0, 0, 0, 1}});
    put_size(children, GridDims{2, 2, 2});
    put_voxels(children, std::vector<VoxCell>{VoxCell{1, 1, 1, 2}});
    put_palette(children, VoxCell{0, 255, 0, 255});
    put_index_map(children);
    put_transform(children, TransformSpec{0, 1, "", "", ""});
    put_group(children, 1, std::vector<std::int32_t>{2, 4});
    put_transform(children, TransformSpec{2, 3, "door_left", "0 0 0", ""});
    put_shape(children, ShapeSpec{3, 0});
    put_transform(children, TransformSpec{4, 5, "door_right", "0 0 0", "105"});
    put_shape(children, ShapeSpec{5, 1});
    const VoxModel scene =
        read_vox_model(wrap(FileSpec{.version = 200}, children));

    VOXEL_CHECK(scene.objects().size() == 2);
    VOXEL_CHECK(scene.placements().size() == 3);
    VOXEL_CHECK(scene.find_object("door_left") != nullptr);
    VOXEL_CHECK(scene.find_object("door_right") != nullptr);
    VOXEL_CHECK(scene.find_object("missing") == nullptr);
    VOXEL_CHECK(scene.placements()[0].object == -1);
    VOXEL_CHECK(scene.placements()[1].parent == 0);
    VOXEL_CHECK(scene.placements()[2].parent == 0);
    VOXEL_CHECK(approx(scene.palette()[1].color.g, 1.0F));

    const Transform left = scene.placements()[1].transform;
    VOXEL_CHECK(approx(left.basis.x, Vec3{1.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(left.origin, Vec3{-0.1F, -0.1F, -0.1F}));
    const Transform right = scene.placements()[2].transform;
    VOXEL_CHECK(approx(determinant(right.basis), 1.0F));
    VOXEL_CHECK(!(right.basis == left.basis));

    Bytes mirror;
    put_size(mirror, GridDims{2, 1, 1});
    put_voxels(mirror, std::vector<VoxCell>{VoxCell{0, 0, 0, 1}});
    put_palette(mirror, VoxCell{255, 255, 255, 255});
    put_transform(mirror, TransformSpec{0, 1, "", "", ""});
    put_group(mirror, 1, std::vector<std::int32_t>{2, 4});
    put_transform(mirror, TransformSpec{2, 3, "plain", "0 0 0", ""});
    put_shape(mirror, ShapeSpec{3, 0});
    put_transform(mirror, TransformSpec{4, 5, "flipped", "0 0 0", "20"});
    put_shape(mirror, ShapeSpec{5, 0});
    const VoxModel mirrored = read_vox_model(wrap(FileSpec{}, mirror));

    VOXEL_CHECK(mirrored.objects().size() == 2);
    const VoxObject* plain = mirrored.find_object("plain");
    const VoxObject* flipped = mirrored.find_object("flipped");
    VOXEL_CHECK(plain != nullptr && flipped != nullptr);
    if (plain != nullptr && flipped != nullptr) {
        VOXEL_CHECK(plain->cells.size() == 2 && flipped->cells.size() == 2);
        VOXEL_CHECK(plain->cells[0] == 1 && plain->cells[1] == 0);
        VOXEL_CHECK(flipped->cells[0] == 0 && flipped->cells[1] == 1);
    }
    VOXEL_CHECK(
        approx(determinant(mirrored.placements()[1].transform.basis), 1.0F));
    VOXEL_CHECK(
        approx(determinant(mirrored.placements()[2].transform.basis), 1.0F));

    VOXEL_CHECK(throws<std::runtime_error>([] {
        Bytes compressed;
        put_size(compressed, GridDims{2, 2, 2});
        put_chunk(compressed, "TDCZ", Bytes{});
        static_cast<void>(read_vox_model(wrap(FileSpec{}, compressed)));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([] {
        Bytes bad = single_model_file();
        bad[1] = static_cast<std::byte>('X');
        static_cast<void>(read_vox_model(bad));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([] {
        Bytes empty;
        put_size(empty, GridDims{1, 1, 1});
        static_cast<void>(
            read_vox_model(wrap(FileSpec{.version = 199}, empty)));
    }));
    VOXEL_CHECK(throws<std::invalid_argument>([] {
        Bytes oversize;
        put_size(oversize, GridDims{257, 1, 1});
        static_cast<void>(read_vox_model(wrap(FileSpec{}, oversize)));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([] {
        const Bytes whole = single_model_file();
        const Bytes truncated{whole.begin(), whole.begin() + 30};
        static_cast<void>(read_vox_model(truncated));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([] {
        Bytes outside;
        put_size(outside, GridDims{2, 2, 2});
        put_voxels(outside, std::vector<VoxCell>{VoxCell{5, 0, 0, 1}});
        static_cast<void>(read_vox_model(wrap(FileSpec{}, outside)));
    }));
}

} // namespace voxel::test
