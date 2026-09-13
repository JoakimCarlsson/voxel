#include "tests/check.hpp"
#include "tests/vox_bytes.hpp"

#include <cstdint>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <voxel/prefab_instance.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] VoxModel two_part_model() {
    Bytes children;
    put_size(children, GridDims{2, 2, 2});
    put_voxels(children, std::vector<VoxCell>{VoxCell{0, 0, 0, 49},
                                              VoxCell{1, 1, 1, 49}});
    put_size(children, GridDims{1, 1, 1});
    put_voxels(children, std::vector<VoxCell>{VoxCell{0, 0, 0, 137}});
    put_palette(children, VoxCell{200, 180, 160, 255});
    put_transform(children, TransformSpec{0, 1, "", "", ""});
    put_group(children, 1, std::vector<std::int32_t>{2, 4});
    put_transform(children, TransformSpec{2, 3, "post", "0 0 0", ""});
    put_shape(children, ShapeSpec{3, 0});
    put_transform(children, TransformSpec{4, 5, "head", "0 0 0", ""});
    put_shape(children, ShapeSpec{5, 1});
    return read_vox_model(wrap(FileSpec{}, children));
}

[[nodiscard]] PrefabNode vox_node(std::int32_t parent, const std::string& name,
                                  PrefabBodyKind body, Vec3 position) {
    PrefabNode node{};
    node.name = name;
    node.parent = parent;
    node.kind = PrefabNodeKind::Vox;
    node.vox.file = "vox/lamppost.vox";
    node.vox.object = name;
    node.vox.body = body;
    node.transform.origin = position;
    return node;
}

} // namespace

void test_prefab_instance() {
    AssetLibrary assets{"assets"};
    assets.add_vox_model("vox/lamppost.vox", two_part_model());

    const VoxModel& registered = assets.vox_model("vox/lamppost.vox");
    VOXEL_CHECK(registered.objects().size() == 2);
    VOXEL_CHECK(&assets.vox_model("vox/lamppost.vox") == &registered);
    VOXEL_CHECK(&assets.vox_model("/vox\\lamppost.vox") == &registered);

    Prefab leaf;
    PrefabNode leaf_root{};
    leaf_root.name = "leaf";
    static_cast<void>(leaf.add_node(std::move(leaf_root)));
    PrefabNode leaf_light{};
    leaf_light.name = "bulb";
    leaf_light.parent = 0;
    leaf_light.kind = PrefabNodeKind::Light;
    leaf_light.light.kind = PrefabLightKind::Point;
    leaf_light.light.range = 3.0F;
    leaf_light.transform.origin = Vec3{0.0F, 1.0F, 0.0F};
    static_cast<void>(leaf.add_node(std::move(leaf_light)));
    assets.add_prefab("prefab/leaf.fab", leaf);

    Prefab root;
    PrefabNode group{};
    group.name = "root";
    group.transform.origin = Vec3{1.0F, 0.0F, 0.0F};
    static_cast<void>(root.add_node(std::move(group)));
    static_cast<void>(root.add_node(
        vox_node(0, "post", PrefabBodyKind::Static, Vec3{0.0F, 0.5F, 0.0F})));
    static_cast<void>(root.add_node(
        vox_node(0, "head", PrefabBodyKind::Dynamic, Vec3{0.0F, 3.0F, 0.0F})));
    PrefabNode visual =
        vox_node(0, "post", PrefabBodyKind::None, Vec3{0.0F, 6.0F, 0.0F});
    visual.name = "post_visual";
    static_cast<void>(root.add_node(std::move(visual)));

    PrefabNode marker{};
    marker.name = "attach";
    marker.parent = 0;
    marker.kind = PrefabNodeKind::Location;
    marker.transform.origin = Vec3{0.0F, 2.0F, 0.0F};
    static_cast<void>(root.add_node(std::move(marker)));

    PrefabNode view{};
    view.name = "view";
    view.parent = 0;
    view.kind = PrefabNodeKind::Camera;
    view.camera.fov_degrees = 40.0F;
    view.camera.z_far = 250.0F;
    view.camera.current = true;
    view.transform.origin = Vec3{0.0F, 5.0F, 0.0F};
    static_cast<void>(root.add_node(std::move(view)));

    PrefabNode nested{};
    nested.name = "child";
    nested.parent = 0;
    nested.kind = PrefabNodeKind::Instance;
    nested.instance = "prefab/leaf.fab";
    nested.transform.origin = Vec3{0.0F, 0.0F, 4.0F};
    static_cast<void>(root.add_node(std::move(nested)));

    Scene scene;
    PrefabInstanceConfig config{};
    config.transform.origin = Vec3{10.0F, 0.0F, 0.0F};
    const PrefabInstance instance =
        instantiate_prefab(scene, assets, root, config);

    VOXEL_CHECK(instance.bodies.size() == 2);
    VOXEL_CHECK(instance.grids.size() == 1);
    VOXEL_CHECK(instance.point_lights.size() == 1);
    VOXEL_CHECK(instance.locations.size() == 1);
    VOXEL_CHECK(instance.cameras.size() == 1);
    VOXEL_CHECK(scene.has_entity(instance.root));
    VOXEL_CHECK(scene.find_entity(instance.root, "root/attach").valid());
    VOXEL_CHECK(scene.voxel_grids().size() == 3);

    VOXEL_CHECK(instance.locations.front().name == "attach");
    VOXEL_CHECK(approx(instance.locations.front().transform.origin,
                       Vec3{11.0F, 2.0F, 0.0F}));

    const PointLight& bulb = scene.point_light(instance.point_lights.front());
    VOXEL_CHECK(approx(bulb.position(), Vec3{11.0F, 1.0F, 4.0F}));
    VOXEL_CHECK(approx(bulb.range(), 3.0F));

    const CameraHandle view_camera = instance.cameras.front();
    const Camera& camera = scene.camera(view_camera);
    VOXEL_CHECK(approx(camera.fov_degrees(), 40.0F));
    VOXEL_CHECK(approx(camera.z_far(), 250.0F));
    VOXEL_CHECK(approx(
        scene.entity_global_transform(scene.camera_entity(view_camera)).origin,
        Vec3{11.0F, 5.0F, 0.0F}));
    // The default config leaves the current camera alone, so a Camera node
    // cannot hijack the editor viewport.
    VOXEL_CHECK(!scene.has_camera(scene.current_camera()));

    const VoxelGrid& post = scene.voxel_grid(instance.grids.front());
    VOXEL_CHECK(post.dims().x == 2 && post.dims().y == 2 && post.dims().z == 2);
    VOXEL_CHECK(approx(post.origin(), Vec3{11.0F, 6.0F, 0.0F}));
    VOXEL_CHECK(post.at(VoxelCoord{0, 0, 1}) == 49);
    VOXEL_CHECK(approx(post.material(49).density,
                       material_preset(MaterialType::Wood).density));

    const VoxelGridHandle head_grid = scene.voxel_body_grid(instance.bodies[1]);
    const VoxelGrid& head = scene.voxel_grid(head_grid);
    VOXEL_CHECK(head.dims().x == 1 && head.dims().y == 1 && head.dims().z == 1);
    VOXEL_CHECK(head.at(VoxelCoord{0, 0, 0}) == 137);
    VOXEL_CHECK(scene.voxel_body_kind(instance.bodies[0]) ==
                VoxelBodyKind::Static);
    VOXEL_CHECK(scene.voxel_body_kind(instance.bodies[1]) ==
                VoxelBodyKind::Dynamic);

    destroy_prefab_instance(scene, instance);
    VOXEL_CHECK(scene.voxel_grids().empty());
    VOXEL_CHECK(scene.voxel_bodies().empty());
    VOXEL_CHECK(scene.point_lights().empty());
    VOXEL_CHECK(!scene.has_camera(view_camera));
    VOXEL_CHECK(!scene.has_entity(instance.root));
    destroy_prefab_instance(scene, instance);

    // With activate_camera the node marked current becomes the scene camera.
    Scene played;
    PrefabInstanceConfig play_config{};
    play_config.activate_camera = true;
    const PrefabInstance play_instance =
        instantiate_prefab(played, assets, root, play_config);
    VOXEL_CHECK(play_instance.cameras.size() == 1);
    VOXEL_CHECK(played.current_camera() == play_instance.cameras.front());
    destroy_prefab_instance(played, play_instance);

    Prefab cyclic;
    PrefabNode cyclic_root{};
    cyclic_root.name = "loop";
    static_cast<void>(cyclic.add_node(std::move(cyclic_root)));
    PrefabNode self{};
    self.parent = 0;
    self.kind = PrefabNodeKind::Instance;
    self.instance = "prefab/loop.fab";
    static_cast<void>(cyclic.add_node(std::move(self)));
    assets.add_prefab("prefab/loop.fab", cyclic);

    Scene looping;
    VOXEL_CHECK(throws<std::runtime_error>([&looping, &assets, &cyclic] {
        static_cast<void>(instantiate_prefab(looping, assets, cyclic,
                                             PrefabInstanceConfig{}));
    }));

    Prefab missing;
    static_cast<void>(missing.add_node(
        vox_node(-1, "absent", PrefabBodyKind::Static, Vec3{})));
    Scene empty;
    VOXEL_CHECK(throws<std::runtime_error>([&empty, &assets, &missing] {
        static_cast<void>(
            instantiate_prefab(empty, assets, missing, PrefabInstanceConfig{}));
    }));

    VOXEL_CHECK(throws<std::invalid_argument>(
        [&assets] { static_cast<void>(assets.prefab("")); }));
    VOXEL_CHECK(throws<std::invalid_argument>(
        [&assets] { static_cast<void>(assets.prefab("../outside.fab")); }));

    assets.clear();
    VOXEL_CHECK(throws<std::runtime_error>(
        [&assets] { static_cast<void>(assets.prefab("prefab/leaf.fab")); }));
}

} // namespace voxel::test
