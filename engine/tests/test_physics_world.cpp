#include "tests/check.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <stdexcept>
#include <voxel/physics_world.hpp>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

void step_seconds(PhysicsWorld& world, float seconds) {
    const float dt = world.settings().fixed_step_seconds;
    const int steps = static_cast<int>(std::lround(seconds / dt));
    for (int i = 0; i < steps; ++i) {
        world.step();
    }
}

void test_handles() {
    PhysicsWorld world;
    VOXEL_CHECK(world.rigid_bodies().empty());
    VOXEL_CHECK(world.static_bodies().empty());
    VOXEL_CHECK(world.step_index() == 0);

    const RigidBodyHandle body = world.create_rigid_body();
    VOXEL_CHECK(world.has_rigid_body(body));
    VOXEL_CHECK(world.rigid_bodies().size() == 1);
    VOXEL_CHECK(!world.has_rigid_body(RigidBodyHandle{}));
    world.destroy_rigid_body(body);
    VOXEL_CHECK(!world.has_rigid_body(body));
    VOXEL_CHECK(throws<std::out_of_range>(
        [&world, body] { static_cast<void>(world.rigid_body(body)); }));

    const StaticBodyHandle floor = world.create_static_body();
    VOXEL_CHECK(world.has_static_body(floor));
    world.static_body(floor).add_box(BoxShape{});
    VOXEL_CHECK(world.static_body(floor).shape_count() == 1);
    world.destroy_static_body(floor);
    VOXEL_CHECK(!world.has_static_body(floor));

    world.set_gravity(Vec3{0.0F, -1.0F, 0.0F});
    VOXEL_CHECK(approx(world.gravity(), Vec3{0.0F, -1.0F, 0.0F}));
    PhysicsSettings settings = world.settings();
    settings.substeps = 0;
    world.set_settings(settings);
    VOXEL_CHECK(world.settings().substeps == 1);
}

void test_free_fall() {
    PhysicsWorld world;
    const RigidBodyHandle handle = world.create_rigid_body();
    RigidBody& body = world.rigid_body(handle);
    body.add_box(BoxShape{});
    body.set_position(Vec3{0.0F, 10.0F, 0.0F});
    step_seconds(world, 1.0F);
    const float g = 9.81F;
    const float h = world.settings().fixed_step_seconds /
                    static_cast<float>(world.settings().substeps);
    const float substeps = 1.0F / h;
    const float expected_drop = 0.5F * g * (1.0F + h) * 1.0F;
    static_cast<void>(substeps);
    VOXEL_CHECK(approx(body.position().y, 10.0F - expected_drop, 2e-3F));
    VOXEL_CHECK(approx(body.linear_velocity().y, -g, 1e-3F));
    VOXEL_CHECK(world.step_index() == 60);
    VOXEL_CHECK(world.stats().awake_bodies == 1);
}

void test_gravity_scale_and_damping() {
    PhysicsWorld world;
    const RigidBodyHandle floating = world.create_rigid_body();
    world.rigid_body(floating).add_box(BoxShape{});
    world.rigid_body(floating).set_gravity_scale(0.0F);
    world.rigid_body(floating).set_linear_velocity(Vec3{1.0F, 0.0F, 0.0F});
    world.rigid_body(floating).set_linear_damp(2.0F);
    step_seconds(world, 1.0F);
    VOXEL_CHECK(approx(world.rigid_body(floating).position().y, 0.0F));
    const float speed = world.rigid_body(floating).linear_velocity().x;
    VOXEL_CHECK(speed > 0.1F && speed < 0.2F);
}

void test_impulses_and_forces() {
    PhysicsWorld world;
    world.set_gravity(Vec3{});
    const RigidBodyHandle handle = world.create_rigid_body();
    RigidBody& body = world.rigid_body(handle);
    body.add_box(BoxShape{});
    body.set_mass(2.0F);
    world.step();
    body.apply_central_impulse(Vec3{10.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(body.linear_velocity(), Vec3{5.0F, 0.0F, 0.0F}));

    body.set_linear_velocity(Vec3{});
    body.apply_central_force(Vec3{4.0F, 0.0F, 0.0F});
    world.step();
    VOXEL_CHECK(approx(body.linear_velocity().x, 2.0F / 60.0F, 1e-5F));
    world.step();
    VOXEL_CHECK(approx(body.linear_velocity().x, 2.0F / 60.0F, 1e-5F));

    body.set_linear_velocity(Vec3{});
    body.set_constant_force(Vec3{4.0F, 0.0F, 0.0F});
    step_seconds(world, 1.0F);
    VOXEL_CHECK(approx(body.linear_velocity().x, 2.0F, 1e-4F));
    body.set_constant_force(Vec3{});

    body.set_linear_velocity(Vec3{});
    body.apply_torque_impulse(Vec3{0.0F, 0.0F, 1.0F});
    const float inertia_z = body.inertia().z.z;
    VOXEL_CHECK(approx(body.angular_velocity().z, 1.0F / inertia_z, 1e-4F));

    body.set_angular_velocity(Vec3{});
    body.apply_impulse(Vec3{0.0F, 1.0F, 0.0F},
                       body.world_center_of_mass() + Vec3{1.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(body.linear_velocity().y, 0.5F));
    VOXEL_CHECK(approx(body.angular_velocity().z, 1.0F / inertia_z, 1e-4F));
    VOXEL_CHECK(approx(body.velocity_at_position(body.world_center_of_mass() +
                                                 Vec3{1.0F, 0.0F, 0.0F})
                           .y,
                       0.5F + 1.0F / inertia_z, 1e-4F));

    body.set_angular_velocity(Vec3{0.0F, 1.0F, 0.0F});
    body.set_linear_velocity(Vec3{});
    step_seconds(world, 1.0F);
    const Vec3 rotated = rotate(body.rotation(), Vec3{1.0F, 0.0F, 0.0F});
    VOXEL_CHECK(
        approx(rotated, Vec3{std::cos(1.0F), 0.0F, -std::sin(1.0F)}, 2e-3F));
}

[[nodiscard]] StaticBodyHandle make_floor(PhysicsWorld& world) {
    const StaticBodyHandle floor = world.create_static_body();
    BoxShape slab{};
    slab.half_extents = Vec3{20.0F, 0.5F, 20.0F};
    slab.transform.origin = Vec3{0.0F, -0.5F, 0.0F};
    world.static_body(floor).add_box(slab);
    return floor;
}

[[nodiscard]] RigidBodyHandle make_cube(PhysicsWorld& world, Vec3 position,
                                        float half = 0.5F) {
    const RigidBodyHandle handle = world.create_rigid_body();
    RigidBody& body = world.rigid_body(handle);
    BoxShape shape{};
    shape.half_extents = Vec3{half, half, half};
    body.add_box(shape);
    body.set_position(position);
    return handle;
}

void test_drop_onto_floor() {
    PhysicsWorld world;
    make_floor(world);
    const RigidBodyHandle cube = make_cube(world, Vec3{0.0F, 2.0F, 0.0F});
    step_seconds(world, 2.0F);
    const RigidBody& body = world.rigid_body(cube);
    const float slop = world.settings().linear_slop;
    VOXEL_CHECK(std::fabs(body.position().y - 0.5F) < slop);
    VOXEL_CHECK(length(body.linear_velocity()) < 1e-2F);
    VOXEL_CHECK(length(body.angular_velocity()) < 1e-2F);
    VOXEL_CHECK(approx(body.position().x, 0.0F, slop));
    VOXEL_CHECK(approx(body.position().z, 0.0F, slop));
    VOXEL_CHECK(approx(rotate(body.rotation(), Vec3{0.0F, 1.0F, 0.0F}),
                       Vec3{0.0F, 1.0F, 0.0F}, 1e-3F));
    VOXEL_CHECK(world.stats().touching_contacts == 1);
    VOXEL_CHECK(world.stats().contact_points == 4);
}

void test_stack() {
    PhysicsWorld world;
    make_floor(world);
    std::array<RigidBodyHandle, 5> cubes{};
    for (std::size_t i = 0; i < cubes.size(); ++i) {
        const float y = 0.5F + static_cast<float>(i) * 1.0F;
        cubes[i] = make_cube(world, Vec3{0.0F, y, 0.0F});
    }
    step_seconds(world, 5.0F);
    for (std::size_t i = 0; i < cubes.size(); ++i) {
        const RigidBody& body = world.rigid_body(cubes[i]);
        const float expected = 0.5F + static_cast<float>(i) * 1.0F;
        VOXEL_CHECK(std::fabs(body.position().y - expected) < 0.01F);
        VOXEL_CHECK(std::fabs(body.position().x) < 0.01F);
        VOXEL_CHECK(std::fabs(body.position().z) < 0.01F);
        VOXEL_CHECK(length(body.linear_velocity()) < 0.02F);
    }
}

void test_restitution() {
    PhysicsWorld world;
    const StaticBodyHandle floor = make_floor(world);
    const RigidBodyHandle cube = make_cube(world, Vec3{0.0F, 2.5F, 0.0F});
    BoxShape bouncy = world.rigid_body(cube).box(0);
    bouncy.material.restitution = 1.0F;
    world.rigid_body(cube).clear_shapes();
    world.rigid_body(cube).add_box(bouncy);
    static_cast<void>(floor);

    float lowest = 10.0F;
    bool landed = false;
    float rebound = 0.0F;
    for (int i = 0; i < 240; ++i) {
        world.step();
        const float y = world.rigid_body(cube).position().y;
        if (!landed && y < lowest) {
            lowest = y;
        }
        if (!landed && world.rigid_body(cube).linear_velocity().y > 0.5F) {
            landed = true;
        }
        if (landed) {
            rebound = std::max(rebound, y);
        }
    }
    VOXEL_CHECK(landed);
    VOXEL_CHECK(rebound > 0.9F * 2.5F);
    VOXEL_CHECK(lowest > 0.45F);
}

void test_friction_on_slope() {
    const auto run = [](float friction) {
        PhysicsWorld world;
        const StaticBodyHandle slope = world.create_static_body();
        BoxShape slab{};
        slab.half_extents = Vec3{20.0F, 0.5F, 20.0F};
        slab.material.friction = friction;
        world.static_body(slope).add_box(slab);
        const Quat tilt =
            quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, radians(20.0F));
        world.static_body(slope).set_rotation(tilt);

        const RigidBodyHandle cube = world.create_rigid_body();
        BoxShape shape{};
        shape.material.friction = friction;
        world.rigid_body(cube).add_box(shape);
        world.rigid_body(cube).set_rotation(tilt);
        const Vec3 up = rotate(tilt, Vec3{0.0F, 1.0F, 0.0F});
        world.rigid_body(cube).set_position(up * (0.5F + 0.5F + 0.002F));
        const Vec3 start = world.rigid_body(cube).position();
        step_seconds(world, 2.0F);
        return length(world.rigid_body(cube).position() - start);
    };
    VOXEL_CHECK(run(0.6F) < 0.02F);
    VOXEL_CHECK(run(0.1F) > 0.5F);
}

void test_sleeping() {
    PhysicsWorld world;
    make_floor(world);
    const RigidBodyHandle cube = make_cube(world, Vec3{0.0F, 0.6F, 0.0F});
    step_seconds(world, 1.5F);
    VOXEL_CHECK(world.rigid_body(cube).sleeping());
    VOXEL_CHECK(world.stats().sleeping_bodies == 1);
    VOXEL_CHECK(world.stats().awake_bodies == 0);
    VOXEL_CHECK(approx(world.rigid_body(cube).position().y, 0.5F, 0.01F));
    const float rested = world.rigid_body(cube).position().y;
    step_seconds(world, 1.0F);
    VOXEL_CHECK(world.rigid_body(cube).position().y == rested);

    world.rigid_body(cube).apply_central_impulse(Vec3{0.0F, 3000.0F, 0.0F});
    VOXEL_CHECK(!world.rigid_body(cube).sleeping());
    world.step();
    VOXEL_CHECK(world.rigid_body(cube).position().y > rested);
}

void test_small_rotating_body_stays_awake() {
    PhysicsWorld world;
    world.set_gravity(Vec3{});
    const RigidBodyHandle cube = make_cube(world, Vec3{}, 0.05F);
    RigidBody& body = world.rigid_body(cube);
    body.set_angular_velocity(Vec3{0.0F, 0.0F, 0.4F});
    step_seconds(world, 1.0F);
    VOXEL_CHECK(!body.sleeping());
    VOXEL_CHECK(approx(body.angular_velocity().z, 0.4F));
    VOXEL_CHECK(approx(rotate(body.rotation(), Vec3{1.0F, 0.0F, 0.0F}),
                       Vec3{std::cos(0.4F), std::sin(0.4F), 0.0F}, 1e-3F));
    body.set_angular_velocity(Vec3{});
    step_seconds(world, 1.0F);
    VOXEL_CHECK(body.sleeping());
}

void test_leaning_body_settles_before_sleep() {
    for (const float half : {0.05F, 0.5F}) {
        PhysicsWorld world;
        static_cast<void>(make_floor(world));
        const float angle = radians(20.0F);
        const float height = half * (std::cos(angle) + std::sin(angle));
        const RigidBodyHandle cube =
            make_cube(world, Vec3{0.0F, height, 0.0F}, half);
        RigidBody& body = world.rigid_body(cube);
        body.set_rotation(quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, angle));
        step_seconds(world, 5.0F);
        VOXEL_CHECK(body.sleeping());
        VOXEL_CHECK(approx(rotate(body.rotation(), Vec3{0.0F, 1.0F, 0.0F}),
                           Vec3{0.0F, 1.0F, 0.0F}, 0.02F));
    }
}

void test_island_sleep_and_wake() {
    PhysicsWorld world;
    make_floor(world);
    std::array<RigidBodyHandle, 3> stack{};
    for (std::size_t i = 0; i < stack.size(); ++i) {
        stack[i] =
            make_cube(world, Vec3{0.0F, 0.55F + static_cast<float>(i), 0.0F});
    }
    step_seconds(world, 3.0F);
    for (const RigidBodyHandle handle : stack) {
        VOXEL_CHECK(world.rigid_body(handle).sleeping());
    }
    VOXEL_CHECK(world.stats().islands == 1);

    const RigidBodyHandle dropped = make_cube(world, Vec3{0.0F, 5.0F, 0.0F});
    step_seconds(world, 1.0F);
    bool any_awake_seen = false;
    for (const RigidBodyHandle handle : stack) {
        any_awake_seen = any_awake_seen || !world.rigid_body(handle).sleeping();
    }
    VOXEL_CHECK(any_awake_seen || world.rigid_body(dropped).sleeping());
    VOXEL_CHECK(approx(world.rigid_body(dropped).position().y, 3.5F, 0.05F));

    step_seconds(world, 3.0F);
    VOXEL_CHECK(world.rigid_body(dropped).sleeping());
    for (const RigidBodyHandle handle : stack) {
        VOXEL_CHECK(world.rigid_body(handle).sleeping());
    }

    world.rigid_body(stack[0]).set_can_sleep(false);
    step_seconds(world, 2.0F);
    for (const RigidBodyHandle handle : stack) {
        VOXEL_CHECK(!world.rigid_body(handle).sleeping());
    }
    VOXEL_CHECK(!world.rigid_body(dropped).sleeping());
    VOXEL_CHECK(world.stats().awake_bodies == 4);

    world.rigid_body(stack[0]).set_can_sleep(true);
    step_seconds(world, 2.0F);
    VOXEL_CHECK(world.stats().sleeping_bodies == 4);

    PhysicsSettings settings = world.settings();
    settings.sleeping_enabled = false;
    world.set_settings(settings);
    world.rigid_body(dropped).set_sleeping(false);
    step_seconds(world, 2.0F);
    VOXEL_CHECK(!world.rigid_body(dropped).sleeping());
}

void test_static_move_wakes() {
    PhysicsWorld world;
    const StaticBodyHandle floor = make_floor(world);
    const RigidBodyHandle cube = make_cube(world, Vec3{0.0F, 0.55F, 0.0F});
    step_seconds(world, 2.0F);
    VOXEL_CHECK(world.rigid_body(cube).sleeping());
    world.static_body(floor).set_position(Vec3{0.0F, -1.0F, 0.0F});
    step_seconds(world, 0.5F);
    VOXEL_CHECK(world.rigid_body(cube).position().y < 0.4F);
}

void test_kinematic_platform_carries_body() {
    PhysicsWorld world;
    const StaticBodyHandle platform = make_floor(world);
    world.static_body(platform).set_kinematic(true);
    const RigidBodyHandle cube = make_cube(world, Vec3{0.0F, 2.0F, 0.0F});
    step_seconds(world, 2.0F);
    VOXEL_CHECK(world.rigid_body(cube).sleeping());
    VOXEL_CHECK(!world.static_body(platform).moving());

    const float dt = world.settings().fixed_step_seconds;
    const float speed = 2.0F;
    for (int i = 0; i < 60; ++i) {
        StaticBody& body = world.static_body(platform);
        body.set_position(body.position() + Vec3{speed * dt, 0.0F, 0.0F});
        world.step();
    }
    const StaticBody& body = world.static_body(platform);
    VOXEL_CHECK(std::fabs(body.linear_velocity().x - speed) < 1e-3F);
    VOXEL_CHECK(approx(body.angular_velocity(), Vec3{}));
    VOXEL_CHECK(!world.rigid_body(cube).sleeping());
    VOXEL_CHECK(world.rigid_body(cube).position().x > 0.5F);
    VOXEL_CHECK(std::fabs(world.rigid_body(cube).position().y - 0.5F) <
                4.0F * world.settings().linear_slop);
}

void test_kinematic_rotation_reports_velocity() {
    PhysicsWorld world;
    const StaticBodyHandle handle = world.create_static_body();
    StaticBody& body = world.static_body(handle);
    BoxShape shape{};
    shape.half_extents = Vec3{1.0F, 0.25F, 1.0F};
    body.add_box(shape);
    body.set_kinematic(true);
    world.step();

    const float dt = world.settings().fixed_step_seconds;
    const float rate = 1.5F;
    body.set_rotation(quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, rate * dt));
    world.step();
    VOXEL_CHECK(std::fabs(body.angular_velocity().y - rate) < 1e-2F);
    VOXEL_CHECK(approx(body.linear_velocity(), Vec3{}));

    body.set_kinematic(false);
    world.step();
    VOXEL_CHECK(approx(body.angular_velocity(), Vec3{}));
}

void test_kinematic_pose_is_visible_without_a_step() {
    PhysicsWorld world;
    const StaticBodyHandle handle = world.create_static_body();
    StaticBody& body = world.static_body(handle);
    BoxShape shape{};
    shape.half_extents = Vec3{0.5F, 0.5F, 0.5F};
    body.add_box(shape);
    body.set_kinematic(true);
    body.set_position(Vec3{4.0F, 0.0F, 0.0F});

    VOXEL_CHECK(approx(body.position(), Vec3{4.0F, 0.0F, 0.0F}));
    RayCastQuery query{};
    query.origin = Vec3{4.0F, 4.0F, 0.0F};
    query.translation = Vec3{0.0F, -8.0F, 0.0F};
    VOXEL_CHECK(world.ray_cast(query).has_value());
    world.step();
    VOXEL_CHECK(approx(body.linear_velocity(), Vec3{}));
}

void test_islands_and_sleep_velocity() {
    PhysicsWorld world;
    make_floor(world);
    std::array<RigidBodyHandle, 3> left{};
    std::array<RigidBodyHandle, 2> right{};
    for (std::size_t i = 0; i < left.size(); ++i) {
        left[i] =
            make_cube(world, Vec3{0.0F, 0.55F + static_cast<float>(i), 0.0F});
    }
    for (std::size_t i = 0; i < right.size(); ++i) {
        right[i] =
            make_cube(world, Vec3{8.0F, 0.55F + static_cast<float>(i), 0.0F});
    }
    step_seconds(world, 1.0F);

    const std::uint32_t left_island = world.rigid_body(left[0]).island();
    const std::uint32_t right_island = world.rigid_body(right[0]).island();
    for (const RigidBodyHandle handle : left) {
        VOXEL_CHECK(world.rigid_body(handle).island() == left_island);
    }
    for (const RigidBodyHandle handle : right) {
        VOXEL_CHECK(world.rigid_body(handle).island() == right_island);
    }
    VOXEL_CHECK(left_island != right_island);
    VOXEL_CHECK(world.stats().islands == 2);

    PhysicsWorld falling;
    const RigidBodyHandle cube = make_cube(falling, Vec3{0.0F, 5.0F, 0.0F});
    falling.step();
    VOXEL_CHECK(falling.rigid_body(cube).sleep_velocity() >
                falling.settings().sleep_velocity_threshold);
    VOXEL_CHECK(falling.rigid_body(cube).island() == cube.index);

    PhysicsWorld resting;
    make_floor(resting);
    const RigidBodyHandle settled = make_cube(resting, Vec3{0.0F, 0.55F, 0.0F});
    step_seconds(resting, 2.0F);
    VOXEL_CHECK(resting.rigid_body(settled).sleeping());
    VOXEL_CHECK(approx(resting.rigid_body(settled).sleep_velocity(), 0.0F));
}

void test_active_contacts_survive_body_replacement() {
    PhysicsWorld world;
    static_cast<void>(make_floor(world));
    for (int i = 0; i < 8; ++i) {
        const auto cube = make_cube(world, Vec3{0.0F, 0.6F, 0.0F});
        step_seconds(world, 1.5F);
        VOXEL_CHECK(world.rigid_body(cube).sleeping());
        world.rigid_body(cube).apply_central_impulse(Vec3{0.0F, 3000.0F, 0.0F});
        world.step();
        VOXEL_CHECK(world.rigid_body(cube).position().y > 0.5F);
        world.destroy_rigid_body(cube);
        world.step();
        VOXEL_CHECK(world.stats().touching_contacts == 0);
    }
}

void test_compound_body_does_not_collide_with_itself() {
    PhysicsWorld world;
    world.set_gravity(Vec3{});
    const auto handle = world.create_rigid_body();
    RigidBody& body = world.rigid_body(handle);
    body.add_box(BoxShape{});
    BoxShape adjacent{};
    adjacent.transform.origin = {1.0F, 0.0F, 0.0F};
    body.add_box(adjacent);
    body.set_linear_velocity({1.0F, 0.0F, 0.0F});
    step_seconds(world, 1.0F);
    VOXEL_CHECK(world.stats().broad_phase_pairs == 0);
    VOXEL_CHECK(world.stats().touching_contacts == 0);
    VOXEL_CHECK(approx(body.linear_velocity(), Vec3{1.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(body.position(), Vec3{1.0F, 0.0F, 0.0F}));
}

void test_debug_settings() {
    PhysicsWorld world;
    VOXEL_CHECK(!world.debug().draw_colliders);
    VOXEL_CHECK(!world.debug().paused);
    VOXEL_CHECK(world.debug().single_steps == 0);
    VOXEL_CHECK(world.debug().color_mode == DebugColorMode::State);
    world.debug().draw_colliders = true;
    world.debug().color_mode = DebugColorMode::Island;
    const PhysicsWorld& readable = world;
    VOXEL_CHECK(readable.debug().draw_colliders);
    VOXEL_CHECK(readable.debug().color_mode == DebugColorMode::Island);

    world.debug().paused = true;
    world.rigid_body(make_cube(world, Vec3{0.0F, 5.0F, 0.0F}));
    const std::uint64_t before = world.step_index();
    world.step();
    VOXEL_CHECK(world.step_index() == before + 1);
}

void test_sleep_flag_and_scene() {
    Scene scene;
    const RigidBodyHandle handle = scene.create_rigid_body();
    VOXEL_CHECK(scene.has_rigid_body(handle));
    RigidBody& body = scene.rigid_body(handle);
    body.add_box(BoxShape{});
    body.set_sleeping(true);
    VOXEL_CHECK(body.sleeping());
    scene.physics().step();
    VOXEL_CHECK(approx(body.position(), Vec3{}));
    VOXEL_CHECK(scene.physics().stats().sleeping_bodies == 1);
    body.set_sleeping(false);
    scene.physics().step();
    VOXEL_CHECK(body.position().y < 0.0F);

    const VoxelGridHandle grid = scene.create_voxel_grid(GridDims{1, 1, 1});
    body.set_voxel_grid(grid);
    VOXEL_CHECK(body.voxel_grid() == grid);
    scene.destroy_voxel_grid(grid);
    VOXEL_CHECK(!body.voxel_grid().valid());

    const StaticBodyHandle floor = scene.create_static_body();
    VOXEL_CHECK(scene.has_static_body(floor));
    VOXEL_CHECK(scene.static_bodies().size() == 1);
    scene.destroy_static_body(floor);
    VOXEL_CHECK(scene.static_bodies().empty());
    scene.destroy_rigid_body(handle);
    VOXEL_CHECK(scene.rigid_bodies().empty());
}

} // namespace

void test_physics_world() {
    test_handles();
    test_free_fall();
    test_gravity_scale_and_damping();
    test_impulses_and_forces();
    test_drop_onto_floor();
    test_stack();
    test_restitution();
    test_friction_on_slope();
    test_sleeping();
    test_small_rotating_body_stays_awake();
    test_leaning_body_settles_before_sleep();
    test_island_sleep_and_wake();
    test_static_move_wakes();
    test_kinematic_platform_carries_body();
    test_kinematic_rotation_reports_velocity();
    test_kinematic_pose_is_visible_without_a_step();
    test_islands_and_sleep_velocity();
    test_active_contacts_survive_body_replacement();
    test_compound_body_does_not_collide_with_itself();
    test_debug_settings();
    test_sleep_flag_and_scene();
}

} // namespace voxel::test
