#include "tests/check.hpp"

#include <cmath>
#include <cstddef>
#include <cstdint>
#include <voxel/scene_debug.hpp>

namespace voxel::test {

namespace {

void add_floor(Scene& scene) {
    const StaticBodyHandle floor = scene.create_static_body();
    BoxShape slab{};
    slab.half_extents = Vec3{20.0F, 0.5F, 20.0F};
    slab.transform.origin = Vec3{0.0F, -0.5F, 0.0F};
    scene.static_body(floor).add_box(slab);
}

void test_crates_are_voxel_bodies() {
    Scene scene;
    add_floor(scene);

    CrateSpawn spawn{};
    spawn.base = Vec3{1.0F, 5.0F, 2.0F};
    spawn.count = 4;
    const std::vector<RigidBodyHandle> column =
        spawn_debug_crates(scene, spawn);
    VOXEL_CHECK(column.size() == 4);
    VOXEL_CHECK(scene.rigid_bodies().size() == 4);
    VOXEL_CHECK(scene.voxel_grids().size() == 4);

    scene.step_physics();
    for (const RigidBodyHandle handle : column) {
        const RigidBody& body = scene.rigid_body(handle);
        VOXEL_CHECK(body.voxel_grid().valid());
        VOXEL_CHECK(scene.has_voxel_grid(body.voxel_grid()));
        const VoxelGrid& grid = scene.voxel_grid(body.voxel_grid());
        VOXEL_CHECK(grid.dims().x == 3);
        VOXEL_CHECK(grid.dims().y == 3);
        VOXEL_CHECK(grid.dims().z == 3);
        VOXEL_CHECK(grid.at(VoxelCoord{1, 1, 1}) != 0);
        VOXEL_CHECK(body.shape_count() == 1);
        VOXEL_CHECK(
            approx(body.box(0).half_extents, Vec3{0.15F, 0.15F, 0.15F}, 1e-4F));
    }

    for (const RigidBodyHandle handle : column) {
        const RigidBody& body = scene.rigid_body(handle);
        const VoxelGrid& grid = scene.voxel_grid(body.voxel_grid());
        VOXEL_CHECK(approx(grid.origin(), body.position()));
        VOXEL_CHECK(approx(body.world_center_of_mass().x, 1.0F, 1e-4F));
        VOXEL_CHECK(approx(body.world_center_of_mass().z, 2.0F, 1e-4F));
    }
}

void test_column_stacks() {
    Scene scene;
    add_floor(scene);
    CrateSpawn spawn{};
    spawn.base = Vec3{0.0F, 0.0F, 0.0F};
    spawn.count = 8;
    const std::vector<RigidBodyHandle> column =
        spawn_debug_crates(scene, spawn);

    const float pitch = 2.0F * spawn.half_extent + 0.1F;
    for (std::size_t i = 0; i < column.size(); ++i) {
        VOXEL_CHECK(approx(scene.rigid_body(column[i]).position().y,
                           static_cast<float>(i) * pitch, 1e-4F));
    }

    int steps = 0;
    while (steps < 600) {
        scene.step_physics();
        ++steps;
        if (steps > 5 && scene.physics().stats().awake_bodies == 0) {
            break;
        }
    }
    VOXEL_CHECK(scene.physics().stats().awake_bodies == 0);
    VOXEL_CHECK(steps < 120);
    VOXEL_CHECK(scene.destruction_stats().failed_voxels == 0);
    const float size = 2.0F * spawn.half_extent;
    for (std::size_t i = 0; i < column.size(); ++i) {
        const RigidBody& body = scene.rigid_body(column[i]);
        VOXEL_CHECK(
            approx(body.position().y, static_cast<float>(i) * size, 0.02F));
        VOXEL_CHECK(approx(rotate(body.rotation(), Vec3{0.0F, 1.0F, 0.0F}),
                           Vec3{0.0F, 1.0F, 0.0F}, 0.02F));
    }
}

void test_crate_size_follows_half_extent() {
    Scene scene;
    CrateSpawn spawn{};
    spawn.half_extent = 0.5F;
    spawn.count = 1;
    const std::vector<RigidBodyHandle> made = spawn_debug_crates(scene, spawn);
    scene.physics().set_gravity({});
    scene.step_physics();
    const VoxelGrid& grid =
        scene.voxel_grid(scene.rigid_body(made[0]).voxel_grid());
    VOXEL_CHECK(grid.dims().x == 10);
    VOXEL_CHECK(approx(scene.rigid_body(made[0]).box(0).half_extents.x, 0.5F));

    CrateSpawn tiny{};
    tiny.half_extent = 0.01F;
    tiny.count = 1;
    const std::vector<RigidBodyHandle> small = spawn_debug_crates(scene, tiny);
    VOXEL_CHECK(
        scene.voxel_grid(scene.rigid_body(small[0]).voxel_grid()).dims().x ==
        1);
}

void test_pyramid_and_clear() {
    Scene scene;
    add_floor(scene);
    CrateSpawn spawn{};
    spawn.count = 4;
    const std::vector<RigidBodyHandle> pyramid =
        spawn_debug_crate_pyramid(scene, spawn);
    VOXEL_CHECK(pyramid.size() == 10);
    VOXEL_CHECK(scene.voxel_grids().size() == 10);

    for (const RigidBodyHandle handle : pyramid) {
        destroy_debug_crate(scene, handle);
    }
    VOXEL_CHECK(scene.rigid_bodies().empty());
    VOXEL_CHECK(scene.voxel_grids().empty());
    destroy_debug_crate(scene, pyramid[0]);
    VOXEL_CHECK(scene.rigid_bodies().empty());
}

void test_many_crates_do_not_throw() {
    Scene scene;
    add_floor(scene);
    CrateSpawn spawn{};
    spawn.count = 90;
    const std::vector<RigidBodyHandle> made = spawn_debug_crates(scene, spawn);
    VOXEL_CHECK(made.size() == 90);
    VOXEL_CHECK(scene.voxel_grids().size() == 90);
    for (int i = 0; i < 10; ++i) {
        scene.step_physics();
    }
    VOXEL_CHECK(scene.physics().stats().awake_bodies == 90);
}

void test_default_crate_breaks_from_four_meters() {
    Scene scene;
    add_floor(scene);
    CrateSpawn spawn{};
    spawn.base = Vec3{0.0F, 4.0F, 0.0F};
    const std::vector<RigidBodyHandle> made = spawn_debug_crates(scene, spawn);
    bool broke{};
    for (int i = 0; i < 180 && !broke; ++i) {
        scene.step_physics();
        broke = scene.destruction_stats().failed_voxels > 0;
    }
    VOXEL_CHECK(broke);
    VOXEL_CHECK(scene.voxel_bodies().size() > 1);
    VOXEL_CHECK(!made.empty());
}

void test_leaning_crates_tip_without_sleeping() {
    for (const float half : {0.05F, 0.15F}) {
        Scene scene;
        add_floor(scene);
        PhysicsSettings settings = scene.physics().settings();
        settings.sleeping_enabled = false;
        settings.gravity = Vec3{};
        scene.physics().set_settings(settings);
        CrateSpawn spawn{};
        spawn.half_extent = half;
        const auto made = spawn_debug_crates(scene, spawn);
        scene.step_physics();
        RigidBody& body = scene.rigid_body(made[0]);
        const float angle = radians(30.0F);
        const Quat rotation =
            quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, angle);
        body.set_rotation(rotation);
        body.set_position(
            Vec3{0.0F, half * (std::cos(angle) + std::sin(angle)), 0.0F} -
            rotate(rotation, body.center_of_mass()));
        scene.physics().set_gravity(Vec3{0.0F, -9.81F, 0.0F});
        for (int i = 0; i < 300; ++i) {
            scene.step_physics();
        }
        const RigidBody& settled = scene.rigid_body(made[0]);
        VOXEL_CHECK(!settled.sleeping());
        VOXEL_CHECK(approx(rotate(settled.rotation(), Vec3{0.0F, 1.0F, 0.0F}),
                           Vec3{0.0F, 1.0F, 0.0F}, 0.02F));
        settings = scene.physics().settings();
        settings.sleeping_enabled = true;
        scene.physics().set_settings(settings);
        for (int i = 0; i < 120; ++i) {
            scene.step_physics();
        }
        VOXEL_CHECK(scene.rigid_body(made[0]).sleeping());
    }
}

void test_pyramid_settles() {
    Scene scene;
    add_floor(scene);
    CrateSpawn spawn{};
    spawn.base = Vec3{3.2F, 0.0F, 3.2F};
    spawn.count = 10;
    const std::vector<RigidBodyHandle> pyramid =
        spawn_debug_crate_pyramid(scene, spawn);
    VOXEL_CHECK(pyramid.size() == 55);

    int steps = 0;
    while (steps < 600) {
        scene.step_physics();
        ++steps;
        if (steps > 5 && scene.physics().stats().awake_bodies == 0) {
            break;
        }
    }
    VOXEL_CHECK(scene.physics().stats().awake_bodies == 0);
    VOXEL_CHECK(scene.physics().stats().sleeping_bodies == 55);
    VOXEL_CHECK(steps < 120);
    VOXEL_CHECK(scene.physics().stats().islands == 1);

    for (const RigidBodyHandle handle : pyramid) {
        const RigidBody& body = scene.rigid_body(handle);
        VOXEL_CHECK(body.position().y > -0.02F);
        VOXEL_CHECK(body.position().y < 4.0F);
    }
}

} // namespace

void test_scene_debug() {
    test_crates_are_voxel_bodies();
    test_crate_size_follows_half_extent();
    test_column_stacks();
    test_pyramid_and_clear();
    test_many_crates_do_not_throw();
    test_default_crate_breaks_from_four_meters();
    test_leaning_crates_tip_without_sleeping();
    test_pyramid_settles();
}

} // namespace voxel::test
