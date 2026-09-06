#include "physics/box_collision.hpp"
#include "tests/check.hpp"

#include <algorithm>
#include <array>
#include <cstdint>

namespace voxel::test {

namespace {

[[nodiscard]] BoxPose box_at(Vec3 center, Vec3 half_extents,
                             Quat rotation = Quat{}) noexcept {
    BoxPose pose{};
    pose.center = center;
    pose.half_extents = half_extents;
    pose.basis = basis_from_quat(rotation);
    return pose;
}

const CollisionTolerances tolerances{};

void test_resting_face_contact() {
    const BoxPose floor =
        box_at(Vec3{0.0F, -0.5F, 0.0F}, Vec3{5.0F, 0.5F, 5.0F});
    const BoxPose cube =
        box_at(Vec3{0.3F, 0.5F - 0.01F, -0.2F}, Vec3{0.5F, 0.5F, 0.5F});
    Manifold manifold{};
    collide_boxes(floor, cube, tolerances, manifold);
    VOXEL_CHECK(manifold.point_count == 4);
    VOXEL_CHECK(approx(manifold.normal, Vec3{0.0F, 1.0F, 0.0F}));
    bool all_penetrating = true;
    bool all_at_midpoint = true;
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        const ManifoldPoint& point = manifold.points[i];
        all_penetrating = all_penetrating && approx(point.separation, -0.01F);
        all_at_midpoint = all_at_midpoint && approx(point.point.y, -0.005F);
        VOXEL_CHECK(std::fabs(point.point.x - 0.3F) < 0.5F + 1e-4F);
        VOXEL_CHECK(std::fabs(point.point.z + 0.2F) < 0.5F + 1e-4F);
    }
    VOXEL_CHECK(all_penetrating);
    VOXEL_CHECK(all_at_midpoint);

    Manifold flipped{};
    collide_boxes(cube, floor, tolerances, flipped);
    VOXEL_CHECK(flipped.point_count == 4);
    VOXEL_CHECK(approx(flipped.normal, Vec3{0.0F, -1.0F, 0.0F}));
}

void test_separated_and_speculative() {
    const BoxPose a = box_at(Vec3{}, Vec3{0.5F, 0.5F, 0.5F});
    Manifold manifold{};
    collide_boxes(a, box_at(Vec3{0.0F, 1.5F, 0.0F}, Vec3{0.5F, 0.5F, 0.5F}),
                  tolerances, manifold);
    VOXEL_CHECK(manifold.point_count == 0);
    VOXEL_CHECK(approx(std::fabs(manifold.separating_axis.y), 1.0F));

    collide_boxes(a, box_at(Vec3{0.0F, 1.6F, 0.0F}, Vec3{0.5F, 0.5F, 0.5F}),
                  tolerances, manifold);
    VOXEL_CHECK(manifold.point_count == 0);

    collide_boxes(a, box_at(Vec3{0.0F, 1.01F, 0.0F}, Vec3{0.5F, 0.5F, 0.5F}),
                  tolerances, manifold);
    VOXEL_CHECK(manifold.point_count == 4);
    VOXEL_CHECK(approx(manifold.normal, Vec3{0.0F, 1.0F, 0.0F}));
    VOXEL_CHECK(approx(manifold.points[0].separation, 0.01F));
    VOXEL_CHECK(approx(manifold.points[0].point.y, 0.505F));
}

void test_edge_contact() {
    const BoxPose floor =
        box_at(Vec3{0.0F, -0.5F, 0.0F}, Vec3{5.0F, 0.5F, 5.0F});
    const float half_diagonal = std::sqrt(2.0F) * 0.5F;
    const BoxPose tilted =
        box_at(Vec3{0.0F, half_diagonal - 0.01F, 0.0F}, Vec3{0.5F, 0.5F, 0.5F},
               quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, radians(45.0F)));
    Manifold manifold{};
    collide_boxes(floor, tilted, tolerances, manifold);
    VOXEL_CHECK(manifold.point_count >= 1 && manifold.point_count <= 2);
    VOXEL_CHECK(approx(manifold.normal, Vec3{0.0F, 1.0F, 0.0F}, 1e-3F));
    VOXEL_CHECK(approx(manifold.points[0].separation, -0.01F, 1e-3F));
    VOXEL_CHECK(std::fabs(manifold.points[0].point.x) < 1e-3F);

    const BoxPose a =
        box_at(Vec3{}, Vec3{0.5F, 0.5F, 0.5F},
               quat_from_axis_angle(Vec3{1.0F, 0.0F, 0.0F}, radians(45.0F)));
    const BoxPose b =
        box_at(Vec3{0.0F, 1.36F, 0.0F}, Vec3{0.5F, 0.5F, 0.5F},
               quat_from_axis_angle(Vec3{0.0F, 0.0F, 1.0F}, radians(45.0F)));
    collide_boxes(a, b, tolerances, manifold);
    VOXEL_CHECK(manifold.point_count == 1);
    VOXEL_CHECK((manifold.points[0].feature_id & 0x40000000U) != 0U);
    VOXEL_CHECK(approx(manifold.normal, Vec3{0.0F, 1.0F, 0.0F}, 1e-3F));
    VOXEL_CHECK(manifold.points[0].separation < 0.0F);
    VOXEL_CHECK(manifold.points[0].separation > -0.1F);
}

void test_reduction_and_warm_start() {
    const BoxPose floor =
        box_at(Vec3{0.0F, -0.5F, 0.0F}, Vec3{5.0F, 0.5F, 5.0F});
    const BoxPose cube =
        box_at(Vec3{0.0F, 0.49F, 0.0F}, Vec3{0.5F, 0.5F, 0.5F},
               quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(30.0F)));
    Manifold manifold{};
    collide_boxes(floor, cube, tolerances, manifold);
    VOXEL_CHECK(manifold.point_count == 4);
    std::array<std::uint32_t, 4> ids{};
    for (std::uint32_t i = 0; i < 4; ++i) {
        ids[i] = manifold.points[i].feature_id;
        manifold.points[i].normal_impulse = 1.0F + static_cast<float>(i);
    }
    std::sort(ids.begin(), ids.end());
    VOXEL_CHECK(std::adjacent_find(ids.begin(), ids.end()) == ids.end());

    BoxPose moved = cube;
    moved.center = moved.center + Vec3{0.001F, 0.0F, 0.002F};
    collide_boxes(floor, moved, tolerances, manifold);
    VOXEL_CHECK(manifold.point_count == 4);
    std::uint32_t persisted = 0;
    for (std::uint32_t i = 0; i < 4; ++i) {
        if (manifold.points[i].persisted) {
            ++persisted;
            VOXEL_CHECK(manifold.points[i].normal_impulse >= 1.0F);
        }
    }
    VOXEL_CHECK(persisted == 4);

    const BoxPose small =
        box_at(Vec3{0.0F, 0.49F, 0.0F}, Vec3{0.2F, 0.5F, 0.2F});
    Manifold small_manifold{};
    collide_boxes(floor, small, tolerances, small_manifold);
    VOXEL_CHECK(small_manifold.point_count == 4);
    collide_boxes(small, floor, tolerances, small_manifold);
    VOXEL_CHECK(small_manifold.point_count == 4);
    VOXEL_CHECK(approx(small_manifold.normal, Vec3{0.0F, -1.0F, 0.0F}));
}

void test_aabb_and_softness() {
    const BoxPose rotated =
        box_at(Vec3{1.0F, 2.0F, 3.0F}, Vec3{1.0F, 1.0F, 1.0F},
               quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(45.0F)));
    const Aabb bounds = box_aabb(rotated);
    const float diagonal = std::sqrt(2.0F);
    VOXEL_CHECK(approx(bounds.min, Vec3{1.0F - diagonal, 1.0F, 3.0F - diagonal},
                       1e-4F));
    VOXEL_CHECK(approx(bounds.max, Vec3{1.0F + diagonal, 3.0F, 3.0F + diagonal},
                       1e-4F));

    const Softness soft =
        make_softness(SoftnessParams{30.0F, 10.0F, 1.0F / 240.0F});
    VOXEL_CHECK(approx(soft.mass_scale + soft.impulse_scale, 1.0F, 1e-6F));
    VOXEL_CHECK(soft.bias_rate > 0.0F);
    const Softness rigid =
        make_softness(SoftnessParams{0.0F, 10.0F, 1.0F / 240.0F});
    VOXEL_CHECK(approx(rigid.mass_scale, 1.0F));
    VOXEL_CHECK(approx(rigid.impulse_scale, 0.0F));
    VOXEL_CHECK(approx(rigid.bias_rate, 0.0F));
}

} // namespace

void test_box_collision() {
    test_resting_face_contact();
    test_separated_and_speculative();
    test_edge_contact();
    test_reduction_and_warm_start();
    test_aabb_and_softness();
}

} // namespace voxel::test
