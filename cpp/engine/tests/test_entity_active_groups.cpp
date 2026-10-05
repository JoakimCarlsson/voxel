#include "scene/render_frame.hpp"
#include "tests/check.hpp"

#include <algorithm>
#include <span>
#include <stdexcept>
#include <string>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] EntityHandle make_cube(Scene& scene, std::string name,
                                     EntityHandle parent, Vec3 origin) {
    Transform transform{};
    transform.origin = origin;
    const EntityHandle entity =
        scene.create_entity({std::move(name), transform, parent});
    const VoxelBodyHandle body = scene.create_voxel_body(
        entity,
        VoxelBodyConfig{GridDims{2, 2, 2}, {}, VoxelBodyKind::Dynamic, -1});
    VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(body));
    constexpr MaterialId material = material_band_first(MaterialType::Wood);
    grid.set_material(material, default_material(material));
    grid.fill(VoxelBox{VoxelCoord{0, 0, 0}, VoxelCoord{1, 1, 1}}, material);
    return entity;
}

[[nodiscard]] bool renders(const Scene& scene, EntityHandle entity) {
    const RenderFrame frame = build_render_frame(scene, Extent{64, 64});
    const VoxelGridHandle grid = scene.find_voxel_grid(entity);
    return std::ranges::any_of(frame.grids, [grid](const RenderGrid& item) {
        return item.handle == grid;
    });
}

void test_local_and_derived_active() {
    Scene scene;
    const EntityHandle branch = scene.create_entity({"Branch"});
    const EntityHandle cube =
        make_cube(scene, "Cube", branch, {0.0F, 5.0F, 0.0F});
    const EntityHandle leaf = scene.create_entity({"Leaf", {}, cube});

    VOXEL_CHECK(scene.is_entity_active(cube));
    VOXEL_CHECK(scene.is_entity_active_in_hierarchy(cube));
    VOXEL_CHECK(scene.entity(cube).active_in_hierarchy());

    scene.set_entity_active(branch, false);
    VOXEL_CHECK(!scene.is_entity_active_in_hierarchy(branch));
    VOXEL_CHECK(!scene.is_entity_active_in_hierarchy(cube));
    VOXEL_CHECK(!scene.is_entity_active_in_hierarchy(leaf));
    VOXEL_CHECK(scene.is_entity_active(cube));
    VOXEL_CHECK(scene.is_entity_active(leaf));

    scene.set_entity_active(leaf, false);
    scene.set_entity_active(branch, true);
    VOXEL_CHECK(scene.is_entity_active_in_hierarchy(cube));
    VOXEL_CHECK(!scene.is_entity_active_in_hierarchy(leaf));

    const EntityHandle born = scene.create_entity({"Born", {}, leaf, true});
    VOXEL_CHECK(scene.is_entity_active(born));
    VOXEL_CHECK(!scene.is_entity_active_in_hierarchy(born));

    scene.reparent_entity(born, branch, true);
    VOXEL_CHECK(scene.is_entity_active_in_hierarchy(born));
    scene.reparent_entity(born, leaf, true);
    VOXEL_CHECK(!scene.is_entity_active_in_hierarchy(born));

    VOXEL_CHECK(!scene.is_entity_active(EntityHandle{}));
    VOXEL_CHECK(!scene.is_entity_active_in_hierarchy(EntityHandle{}));
}

void test_inactive_stops_rendering_and_simulation() {
    Scene scene;
    const EntityHandle branch = scene.create_entity({"Branch"});
    const EntityHandle cube =
        make_cube(scene, "Cube", branch, {0.0F, 5.0F, 0.0F});
    const RigidBodyHandle body = scene.find_rigid_body(cube);
    scene.rigid_body(body).set_linear_velocity(Vec3{0.0F, -3.0F, 0.0F});

    VOXEL_CHECK(renders(scene, cube));
    scene.step_physics();
    VOXEL_CHECK(scene.rigid_body(body).position().y < 5.0F);

    scene.set_entity_active(branch, false);
    VOXEL_CHECK(!scene.rigid_body(body).simulated());
    VOXEL_CHECK(!renders(scene, cube));

    const Transform frozen = scene.rigid_body(body).transform();
    const Vec3 velocity = scene.rigid_body(body).linear_velocity();
    for (int i = 0; i < 30; ++i) {
        scene.step_physics();
    }
    VOXEL_CHECK(approx(scene.rigid_body(body).position(), frozen.origin));
    VOXEL_CHECK(approx(scene.rigid_body(body).linear_velocity(), velocity));
    VOXEL_CHECK(scene.physics().stats().inactive_bodies == 1);
    VOXEL_CHECK(scene.physics().stats().awake_bodies == 0);
    VOXEL_CHECK(!scene
                     .ray_cast(RayCastQuery{Vec3{-5.0F, frozen.origin.y, 0.0F},
                                            Vec3{10.0F, 0.0F, 0.0F}})
                     .has_value());

    scene.set_entity_active(branch, true);
    VOXEL_CHECK(scene.rigid_body(body).simulated());
    VOXEL_CHECK(renders(scene, cube));
    VOXEL_CHECK(approx(scene.rigid_body(body).position(), frozen.origin));
    VOXEL_CHECK(approx(scene.rigid_body(body).linear_velocity(), velocity));
    scene.step_physics();
    VOXEL_CHECK(scene.rigid_body(body).position().y < frozen.origin.y);
}

void test_static_body_and_light_follow_active_state() {
    Scene scene;
    const EntityHandle rig = scene.create_entity({"Rig"});
    const EntityHandle lamp = scene.create_entity({"Lamp", {}, rig});
    static_cast<void>(scene.create_point_light(lamp));
    const EntityHandle ground = scene.create_entity({"Ground", {}, rig});
    const StaticBodyHandle slab = scene.create_static_body(ground);
    BoxShape box{};
    box.half_extents = Vec3{1.0F, 0.1F, 1.0F};
    static_cast<void>(scene.static_body(slab).add_box(box));

    VOXEL_CHECK(build_render_frame(scene, Extent{16, 16}).lights.size() == 1);
    scene.set_entity_active(rig, false);
    VOXEL_CHECK(build_render_frame(scene, Extent{16, 16}).lights.empty());
    VOXEL_CHECK(!scene.static_body(slab).simulated());
    scene.step_physics();
    VOXEL_CHECK(scene.physics().stats().static_bodies == 0);

    scene.set_entity_active(rig, true);
    VOXEL_CHECK(scene.static_body(slab).simulated());
    VOXEL_CHECK(build_render_frame(scene, Extent{16, 16}).lights.size() == 1);
    scene.step_physics();
    VOXEL_CHECK(scene.physics().stats().static_bodies == 1);
}

void test_inactive_camera_leaves_the_frame_without_one() {
    Scene scene;
    const EntityHandle rig = scene.create_entity({"Rig"});
    const CameraHandle camera = scene.create_camera(rig);
    scene.set_current_camera(camera);
    VOXEL_CHECK(build_render_frame(scene, Extent{16, 16}).camera.has_value());
    scene.set_entity_active(rig, false);
    VOXEL_CHECK(scene.find_current_camera() == nullptr);
    VOXEL_CHECK(!build_render_frame(scene, Extent{16, 16}).camera.has_value());
    scene.set_entity_active(rig, true);
    VOXEL_CHECK(build_render_frame(scene, Extent{16, 16}).camera.has_value());
}

void test_component_attached_to_inactive_entity_is_inert() {
    Scene scene;
    const EntityHandle branch = scene.create_entity({"Branch"});
    scene.set_entity_active(branch, false);
    const EntityHandle child = scene.create_entity({"Child", {}, branch});
    const RigidBodyHandle body = scene.create_rigid_body(child);
    VOXEL_CHECK(!scene.rigid_body(body).simulated());
    const EntityHandle cube = make_cube(scene, "Cube", branch, {});
    VOXEL_CHECK(!scene.rigid_body(scene.find_rigid_body(cube)).simulated());
    VOXEL_CHECK(!renders(scene, cube));
}

void test_deactivation_preserves_sleep_state() {
    Scene scene;
    const EntityHandle ground = scene.create_entity({"Ground"});
    const StaticBodyHandle slab = scene.create_static_body(ground);
    BoxShape box{};
    box.half_extents = Vec3{2.0F, 0.1F, 2.0F};
    box.transform.origin = Vec3{0.0F, -0.1F, 0.0F};
    static_cast<void>(scene.static_body(slab).add_box(box));

    const EntityHandle branch = scene.create_entity({"Branch"});
    const EntityHandle cube =
        make_cube(scene, "Cube", branch, {0.0F, 0.0F, 0.0F});
    const RigidBodyHandle body = scene.find_rigid_body(cube);
    for (int i = 0; i < 240; ++i) {
        scene.step_physics();
    }
    VOXEL_CHECK(scene.rigid_body(body).sleeping());

    const Transform resting = scene.rigid_body(body).transform();
    scene.set_entity_active(branch, false);
    scene.step_physics();
    VOXEL_CHECK(scene.rigid_body(body).sleeping());

    scene.set_entity_active(branch, true);
    scene.step_physics();
    VOXEL_CHECK(scene.rigid_body(body).sleeping());
    VOXEL_CHECK(approx(scene.rigid_body(body).position(), resting.origin));
    VOXEL_CHECK(scene.physics().stats().sleeping_bodies == 1);
}

void test_inactive_entity_still_destroys() {
    Scene scene;
    const EntityHandle branch = scene.create_entity({"Branch"});
    const EntityHandle cube = make_cube(scene, "Cube", branch, {});
    scene.add_entity_to_group(cube, "targets");
    scene.set_entity_active(branch, false);
    scene.queue_destroy_entity(cube);
    VOXEL_CHECK(scene.is_destroy_queued(cube));
    VOXEL_CHECK(scene.has_entity(cube));
    scene.flush_destroy_queue();
    VOXEL_CHECK(!scene.has_entity(cube));
    VOXEL_CHECK(scene.group_entities("targets").empty());
}

void test_active_changes_are_recorded() {
    Scene scene;
    const EntityHandle branch = scene.create_entity({"Branch"});
    const EntityHandle child = scene.create_entity({"Child", {}, branch});
    scene.flush_destroy_queue();
    scene.set_entity_active(branch, false);
    std::vector<EntityHandle> changed;
    for (const SceneChange& change : scene.changes()) {
        if (change.kind == SceneChangeKind::EntityActiveChanged) {
            changed.push_back(change.entity);
        }
    }
    VOXEL_CHECK(changed.size() == 2);
    VOXEL_CHECK(changed[0] == branch);
    VOXEL_CHECK(changed[1] == child);
    const std::size_t before = scene.changes().size();
    scene.set_entity_active(branch, false);
    VOXEL_CHECK(scene.changes().size() == before);
}

void test_groups_are_deterministic_and_generation_safe() {
    Scene scene;
    const EntityHandle first = scene.create_entity({"First"});
    const EntityHandle second = scene.create_entity({"Second"});
    const EntityHandle third = scene.create_entity({"Third"});

    scene.add_entity_to_group(third, "targets");
    scene.add_entity_to_group(first, "targets");
    scene.add_entity_to_group(second, "targets");
    scene.add_entity_to_group(second, "props");
    scene.add_entity_to_group(second, "targets");

    VOXEL_CHECK(scene.group_names().size() == 2);
    VOXEL_CHECK(scene.group_names()[0] == "props");
    VOXEL_CHECK(scene.group_names()[1] == "targets");
    const std::span<const EntityHandle> targets =
        scene.group_entities("targets");
    VOXEL_CHECK(targets.size() == 3);
    VOXEL_CHECK(std::ranges::is_sorted(targets, {}, &EntityHandle::index));
    VOXEL_CHECK(targets[0] == first);
    VOXEL_CHECK(targets[1] == second);
    VOXEL_CHECK(targets[2] == third);
    VOXEL_CHECK(scene.entity(second).groups().size() == 2);
    VOXEL_CHECK(scene.entity(second).groups()[0] == "props");
    VOXEL_CHECK(scene.entity(second).groups()[1] == "targets");
    VOXEL_CHECK(scene.entity_in_group(second, "props"));
    VOXEL_CHECK(!scene.entity_in_group(first, "props"));
    VOXEL_CHECK(scene.group_entities("missing").empty());

    scene.remove_entity_from_group(second, "props");
    VOXEL_CHECK(scene.group_names().size() == 1);
    VOXEL_CHECK(!scene.entity_in_group(second, "props"));
    scene.remove_entity_from_group(second, "props");

    scene.destroy_entity(second);
    VOXEL_CHECK(scene.group_entities("targets").size() == 2);
    const EntityHandle reused = scene.create_entity({"Reused"});
    VOXEL_CHECK(reused.index == second.index);
    VOXEL_CHECK(!scene.entity_in_group(reused, "targets"));
    VOXEL_CHECK(!scene.entity_in_group(second, "targets"));
    VOXEL_CHECK(std::ranges::find(scene.group_entities("targets"), reused) ==
                scene.group_entities("targets").end());

    scene.destroy_entity(first);
    scene.destroy_entity(third);
    VOXEL_CHECK(scene.group_names().empty());
    VOXEL_CHECK(scene.group_entities("targets").empty());

    VOXEL_CHECK(throws<std::invalid_argument>(
        [&scene, reused] { scene.add_entity_to_group(reused, ""); }));
    VOXEL_CHECK(throws<std::out_of_range>(
        [&scene, second] { scene.add_entity_to_group(second, "targets"); }));
}

void test_group_membership_survives_reparenting() {
    Scene scene;
    const EntityHandle branch = scene.create_entity({"Branch"});
    const EntityHandle cube = scene.create_entity({"Cube", {}, branch});
    scene.add_entity_to_group(cube, "targets");
    scene.reparent_entity(cube, {}, true);
    VOXEL_CHECK(scene.entity_in_group(cube, "targets"));
    VOXEL_CHECK(scene.group_entities("targets").size() == 1);

    scene.destroy_entity(branch);
    VOXEL_CHECK(scene.group_entities("targets").size() == 1);
}

void test_destroying_a_branch_removes_descendants_from_groups() {
    Scene scene;
    const EntityHandle branch = scene.create_entity({"Branch"});
    const EntityHandle cube = scene.create_entity({"Cube", {}, branch});
    scene.add_entity_to_group(cube, "targets");
    scene.add_entity_to_group(branch, "targets");
    VOXEL_CHECK(scene.group_entities("targets").size() == 2);
    scene.destroy_entity(branch);
    VOXEL_CHECK(scene.group_names().empty());
}

} // namespace

void test_entity_active_groups() {
    test_local_and_derived_active();
    test_inactive_stops_rendering_and_simulation();
    test_static_body_and_light_follow_active_state();
    test_inactive_camera_leaves_the_frame_without_one();
    test_component_attached_to_inactive_entity_is_inert();
    test_deactivation_preserves_sleep_state();
    test_inactive_entity_still_destroys();
    test_active_changes_are_recorded();
    test_groups_are_deterministic_and_generation_safe();
    test_group_membership_survives_reparenting();
    test_destroying_a_branch_removes_descendants_from_groups();
}

} // namespace voxel::test
