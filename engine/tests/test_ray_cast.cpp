#include "physics/ray_cast.hpp"
#include "tests/check.hpp"

#include <limits>
#include <voxel/physics_world.hpp>

namespace voxel::test {

namespace {

void test_box_ray_cast() {
    const BoxPose box{Vec3{1.0F, 2.0F, 3.0F}, Vec3{4.0F, 0.0F, 0.0F}, {}};
    const RayCastQuery query{Vec3{}, Vec3{10.0F, 0.0F, 0.0F}};
    const BoxRayCastHit hit = ray_cast_box(query, box, 1.0F);
    VOXEL_CHECK(hit.hit);
    VOXEL_CHECK(approx(hit.fraction, 0.3F));
    VOXEL_CHECK(approx(hit.position, Vec3{3.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(hit.normal, Vec3{-1.0F, 0.0F, 0.0F}));

    VOXEL_CHECK(
        !ray_cast_box(RayCastQuery{Vec3{}, Vec3{2.0F, 0.0F, 0.0F}}, box, 1.0F)
             .hit);
    VOXEL_CHECK(!ray_cast_box(RayCastQuery{Vec3{4.0F, 0.0F, 0.0F},
                                           Vec3{10.0F, 0.0F, 0.0F}},
                              box, 1.0F)
                     .hit);
    VOXEL_CHECK(!ray_cast_box(RayCastQuery{Vec3{3.0F, 0.0F, 0.0F},
                                           Vec3{10.0F, 0.0F, 0.0F}},
                              box, 1.0F)
                     .hit);
    VOXEL_CHECK(!ray_cast_box(RayCastQuery{Vec3{0.0F, 3.0F, 0.0F},
                                           Vec3{10.0F, 0.0F, 0.0F}},
                              box, 1.0F)
                     .hit);
}

void test_rotated_box_ray_cast() {
    BoxPose box{};
    box.half_extents = Vec3{2.0F, 0.5F, 0.5F};
    box.center = Vec3{0.0F, 0.0F, -5.0F};
    box.basis = basis_from_quat(quat_from_axis_angle(world_up, radians(90.0F)));
    const BoxRayCastHit hit =
        ray_cast_box(RayCastQuery{Vec3{}, Vec3{0.0F, 0.0F, -10.0F}}, box, 1.0F);
    VOXEL_CHECK(hit.hit);
    VOXEL_CHECK(approx(hit.position, Vec3{0.0F, 0.0F, -3.0F}));
    VOXEL_CHECK(approx(hit.normal, Vec3{0.0F, 0.0F, 1.0F}));
}

void test_world_ray_cast() {
    PhysicsWorld world;
    const StaticBodyHandle fixed = world.create_static_body();
    StaticBody& wall = world.static_body(fixed);
    wall.set_position(Vec3{0.0F, 0.0F, -8.0F});
    wall.add_box(BoxShape{});

    const RigidBodyHandle rigid = world.create_rigid_body();
    RigidBody& target = world.rigid_body(rigid);
    target.set_position(Vec3{0.0F, 0.0F, -4.0F});
    target.add_box(BoxShape{});
    BoxShape offset{};
    offset.transform.origin = Vec3{2.0F, 0.0F, 0.0F};
    target.add_box(offset);

    const RayCastQuery query{Vec3{}, Vec3{0.0F, 0.0F, -10.0F}};
    const auto hit = world.ray_cast(query);
    VOXEL_CHECK(hit.has_value());
    if (hit) {
        VOXEL_CHECK(hit->rigid_body == rigid);
        VOXEL_CHECK(!hit->static_body.valid());
        VOXEL_CHECK(!hit->is_static());
        VOXEL_CHECK(hit->shape == 0);
        VOXEL_CHECK(approx(hit->fraction, 0.35F));
        VOXEL_CHECK(approx(hit->distance(query), 3.5F));
        VOXEL_CHECK(approx(hit->normal, Vec3{0.0F, 0.0F, 1.0F}));
    }

    target.set_sleeping(true);
    static_cast<void>(world.ray_cast(query));
    VOXEL_CHECK(target.sleeping());

    const auto offset_hit = world.ray_cast(
        RayCastQuery{Vec3{2.0F, 0.0F, 0.0F}, Vec3{0.0F, 0.0F, -10.0F}});
    VOXEL_CHECK(offset_hit.has_value());
    if (offset_hit) {
        VOXEL_CHECK(offset_hit->rigid_body == rigid);
        VOXEL_CHECK(offset_hit->shape == 1);
    }

    target.set_position(Vec3{5.0F, 0.0F, -4.0F});
    const auto static_hit = world.ray_cast(query);
    VOXEL_CHECK(static_hit.has_value());
    if (static_hit) {
        VOXEL_CHECK(static_hit->static_body == fixed);
        VOXEL_CHECK(static_hit->is_static());
        VOXEL_CHECK(approx(static_hit->fraction, 0.75F));
    }

    VOXEL_CHECK(!world.ray_cast(RayCastQuery{Vec3{}, Vec3{0.0F, 0.0F, 0.0F}})
                     .has_value());
    VOXEL_CHECK(!world
                     .ray_cast(RayCastQuery{
                         Vec3{}, Vec3{std::numeric_limits<float>::infinity(),
                                      0.0F, 0.0F}})
                     .has_value());
}

void test_deterministic_tie() {
    PhysicsWorld world;
    const RigidBodyHandle first = world.create_rigid_body();
    const RigidBodyHandle second = world.create_rigid_body();
    world.rigid_body(first).set_position(Vec3{0.0F, 0.0F, -2.0F});
    world.rigid_body(second).set_position(Vec3{0.0F, 0.0F, -2.0F});
    world.rigid_body(first).add_box(BoxShape{});
    world.rigid_body(second).add_box(BoxShape{});
    const auto hit =
        world.ray_cast(RayCastQuery{Vec3{}, Vec3{0.0F, 0.0F, -5.0F}});
    VOXEL_CHECK(hit.has_value());
    if (hit) {
        VOXEL_CHECK(hit->rigid_body == first);
    }
}

} // namespace

void test_ray_cast() {
    test_box_ray_cast();
    test_rotated_box_ray_cast();
    test_world_ray_cast();
    test_deterministic_tie();
}

} // namespace voxel::test
