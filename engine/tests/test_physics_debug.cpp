#include "physics/physics_debug.hpp"
#include "tests/check.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>

namespace voxel::test {

namespace {

void add_floor(PhysicsWorld& world) {
    const StaticBodyHandle floor = world.create_static_body();
    BoxShape slab{};
    slab.half_extents = Vec3{20.0F, 0.5F, 20.0F};
    slab.transform.origin = Vec3{0.0F, -0.5F, 0.0F};
    world.static_body(floor).add_box(slab);
}

[[nodiscard]] RigidBodyHandle add_cube(PhysicsWorld& world, Vec3 position) {
    const RigidBodyHandle handle = world.create_rigid_body();
    world.rigid_body(handle).add_box(BoxShape{});
    world.rigid_body(handle).set_position(position);
    return handle;
}

[[nodiscard]] bool has_color(const DebugLines& lines, Color color) {
    const std::span<const DebugVertex> vertices = lines.vertices();
    return std::any_of(vertices.begin(), vertices.end(),
                       [color](const DebugVertex& vertex) {
                           return approx(vertex.color.r, color.r, 1e-3F) &&
                                  approx(vertex.color.g, color.g, 1e-3F) &&
                                  approx(vertex.color.b, color.b, 1e-3F);
                       });
}

void test_flags_gate_output() {
    PhysicsWorld world;
    add_floor(world);
    add_cube(world, Vec3{0.0F, 3.0F, 0.0F});
    world.step();

    DebugLines lines;
    build_physics_debug_lines(world, lines);
    VOXEL_CHECK(lines.empty());

    world.debug().draw_colliders = true;
    build_physics_debug_lines(world, lines);
    VOXEL_CHECK(lines.line_count() == 24);

    lines.clear();
    world.debug().draw_bounds = true;
    build_physics_debug_lines(world, lines);
    VOXEL_CHECK(lines.line_count() == 48);

    lines.clear();
    world.debug().draw_colliders = false;
    world.debug().draw_bounds = false;
    world.debug().draw_centers_of_mass = true;
    build_physics_debug_lines(world, lines);
    VOXEL_CHECK(lines.line_count() == 3);

    lines.clear();
    world.debug().draw_centers_of_mass = false;
    world.debug().draw_sleep = true;
    build_physics_debug_lines(world, lines);
    VOXEL_CHECK(lines.line_count() == 3);
}

void test_state_colors() {
    PhysicsWorld world;
    add_floor(world);
    const RigidBodyHandle cube = add_cube(world, Vec3{0.0F, 3.0F, 0.0F});
    world.debug().draw_colliders = true;
    world.step();

    DebugLines awake;
    build_physics_debug_lines(world, awake);
    VOXEL_CHECK(has_color(awake, Color{0.22F, 0.22F, 0.26F}));
    VOXEL_CHECK(has_color(awake, Color{0.30F, 0.85F, 0.35F}));
    VOXEL_CHECK(!has_color(awake, Color{0.55F, 0.58F, 0.62F}));

    world.rigid_body(cube).set_sleeping(true);
    world.step();
    DebugLines asleep;
    build_physics_debug_lines(world, asleep);
    VOXEL_CHECK(has_color(asleep, Color{0.55F, 0.58F, 0.62F}));
    VOXEL_CHECK(!has_color(asleep, Color{0.30F, 0.85F, 0.35F}));

    world.rigid_body(cube).set_sleeping(false);
    world.debug().color_mode = DebugColorMode::Island;
    world.step();
    DebugLines island;
    build_physics_debug_lines(world, island);
    VOXEL_CHECK(has_color(island, hue_color(world.rigid_body(cube).island())));
    VOXEL_CHECK(has_color(island, Color{0.22F, 0.22F, 0.26F}));
}

void test_contacts_and_islands() {
    PhysicsWorld world;
    add_floor(world);
    add_cube(world, Vec3{0.0F, 0.5F, 0.0F});
    world.debug().draw_contacts = true;
    for (int i = 0; i < 30; ++i) {
        world.step();
    }
    VOXEL_CHECK(world.stats().touching_contacts == 1);

    DebugLines lines;
    build_physics_debug_lines(world, lines);
    VOXEL_CHECK(lines.line_count() ==
                std::size_t{3} * world.stats().contact_points);

    lines.clear();
    world.debug().draw_contact_normals = true;
    build_physics_debug_lines(world, lines);
    VOXEL_CHECK(lines.line_count() ==
                std::size_t{4} * world.stats().contact_points);

    lines.clear();
    world.debug().draw_contacts = false;
    world.debug().draw_contact_normals = false;
    world.debug().draw_island_bounds = true;
    build_physics_debug_lines(world, lines);
    VOXEL_CHECK(lines.line_count() == 12);
}

} // namespace

void test_physics_debug() {
    test_flags_gate_output();
    test_state_colors();
    test_contacts_and_islands();
}

} // namespace voxel::test
