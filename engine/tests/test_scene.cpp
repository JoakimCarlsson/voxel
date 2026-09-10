#include "core/slot_map.hpp"
#include "tests/check.hpp"

#include <stdexcept>
#include <string>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

struct StringTag;

void test_slot_map() {
    SlotMap<std::string, StringTag> map;
    const auto first = map.emplace("first");
    const auto second = map.emplace(5, 'x');
    VOXEL_CHECK(map.size() == 2);
    VOXEL_CHECK(first.valid() && second.valid());
    VOXEL_CHECK(first != second);
    VOXEL_CHECK(map.at(first) == "first");
    VOXEL_CHECK(map.at(second) == "xxxxx");
    VOXEL_CHECK(map.contains(first));
    VOXEL_CHECK(!map.contains(Handle<StringTag>{}));

    map.erase(first);
    VOXEL_CHECK(map.size() == 1);
    VOXEL_CHECK(!map.contains(first));
    VOXEL_CHECK(map.find(first) == nullptr);
    VOXEL_CHECK(throws<std::out_of_range>(
        [&map, first] { static_cast<void>(map.at(first)); }));
    VOXEL_CHECK(throws<std::out_of_range>([&map, first] { map.erase(first); }));

    const auto reused = map.emplace("reused");
    VOXEL_CHECK(reused.index == first.index);
    VOXEL_CHECK(reused.generation != first.generation);
    VOXEL_CHECK(!map.contains(first));
    VOXEL_CHECK(map.at(reused) == "reused");
    VOXEL_CHECK(map.handles().size() == 2);
}

} // namespace

void test_scene() {
    test_slot_map();

    Scene scene;
    const EntityHandle root = scene.create_entity({"root"});
    Transform local{};
    local.origin = {1.0F, 2.0F, 3.0F};
    const EntityHandle child = scene.create_entity({"child", local, root});
    VOXEL_CHECK(scene.find_entity(root, "child") == child);
    VOXEL_CHECK(approx(scene.entity_global_transform(child).origin,
                       Vec3{1.0F, 2.0F, 3.0F}));
    Transform root_pose{};
    root_pose.origin = {5.0F, 0.0F, 0.0F};
    scene.set_entity_transform(root, root_pose);
    VOXEL_CHECK(approx(scene.entity_global_transform(child).origin,
                       Vec3{6.0F, 2.0F, 3.0F}));
    scene.reparent_entity(child, {}, true);
    VOXEL_CHECK(
        approx(scene.entity(child).transform().origin, Vec3{6.0F, 2.0F, 3.0F}));
    scene.destroy_entity(root);
    VOXEL_CHECK(!scene.current_camera().valid());
    VOXEL_CHECK(scene.find_current_camera() == nullptr);
    VOXEL_CHECK(scene.voxel_grids().empty());

    const CameraHandle camera = scene.create_camera();
    VOXEL_CHECK(scene.has_camera(camera));
    scene.camera(camera).set_perspective(60.0F, ClipRange{0.1F, 50.0F});
    VOXEL_CHECK(approx(scene.camera(camera).fov_degrees(), 60.0F));
    VOXEL_CHECK(scene.find_current_camera() == nullptr);

    scene.set_current_camera(camera);
    VOXEL_CHECK(scene.current_camera() == camera);
    VOXEL_CHECK(scene.find_current_camera() == &scene.camera(camera));

    const CameraHandle other = scene.create_camera();
    VOXEL_CHECK(other != camera);
    scene.destroy_camera(other);
    VOXEL_CHECK(!scene.has_camera(other));
    VOXEL_CHECK(throws<std::out_of_range>(
        [&scene, other] { static_cast<void>(scene.camera(other)); }));
    VOXEL_CHECK(throws<std::out_of_range>(
        [&scene, other] { scene.set_current_camera(other); }));
    VOXEL_CHECK(scene.current_camera() == camera);

    scene.destroy_camera(camera);
    VOXEL_CHECK(!scene.current_camera().valid());
    VOXEL_CHECK(scene.find_current_camera() == nullptr);

    const VoxelGridHandle grid =
        scene.create_voxel_grid(GridDims{2, 2, 2}, Vec3{1.0F, 0.0F, 0.0F});
    VOXEL_CHECK(scene.has_voxel_grid(grid));
    VOXEL_CHECK(scene.voxel_grids().size() == 1);
    VOXEL_CHECK(scene.voxel_grids()[0] == grid);
    scene.voxel_grid(grid).set(VoxelCoord{1, 1, 1}, 3);
    VOXEL_CHECK(scene.voxel_grid(grid).at(VoxelCoord{1, 1, 1}) == 3);
    VOXEL_CHECK(approx(scene.voxel_grid(grid).origin().x, 1.0F));
    scene.destroy_voxel_grid(grid);
    VOXEL_CHECK(!scene.has_voxel_grid(grid));
    VOXEL_CHECK(scene.voxel_grids().empty());

    scene.environment().set_sky_energy(-1.0F);
    VOXEL_CHECK(approx(scene.environment().sky_energy(), 0.0F));
    scene.environment().set_exposure(0.0F);
    VOXEL_CHECK(scene.environment().exposure() > 0.0F);
    scene.environment().set_ambient_occlusion_distance(1000.0F);
    VOXEL_CHECK(
        approx(scene.environment().ambient_occlusion_distance(), 50.0F));
    scene.environment().set_ambient_occlusion_intensity(3.0F);
    VOXEL_CHECK(
        approx(scene.environment().ambient_occlusion_intensity(), 1.0F));
    VOXEL_CHECK(scene.environment().background_mode() == BackgroundMode::Sky);
    VOXEL_CHECK(scene.environment().ambient_source() == AmbientSource::Sky);
    VOXEL_CHECK(scene.environment().tonemapper() == Tonemapper::Aces);
    scene.environment().set_sky_top_color(Color{0.1F, 0.2F, 0.3F});
    VOXEL_CHECK(approx(scene.environment().sky_top_color().b, 0.3F));
    scene.environment().set_ambient_energy(0.5F);
    VOXEL_CHECK(approx(scene.environment().ambient_energy(), 0.5F));
    VOXEL_CHECK(approx(scene.environment().background_color().b, 0.035F));

    Scene moved = std::move(scene);
    VOXEL_CHECK(approx(moved.environment().sky_top_color().b, 0.3F));
}

} // namespace voxel::test
