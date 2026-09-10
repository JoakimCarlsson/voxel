#include "physics/shape_cast.hpp"
#include "tests/check.hpp"

#include <array>
#include <cmath>
#include <cstdint>
#include <limits>
#include <voxel/physics_world.hpp>

namespace voxel::test {

namespace {

constexpr float test_linear_slop = 0.005F;
constexpr CollisionTolerances test_tolerances{4.0F * test_linear_slop,
                                              test_linear_slop};

[[nodiscard]] BoxPose pose_at(Vec3 half_extents, Vec3 center) noexcept {
    return BoxPose{half_extents, center, Basis{}};
}

[[nodiscard]] BoxPose rotated_pose_at(Vec3 half_extents, Vec3 center,
                                      float degrees_about_up) noexcept {
    return BoxPose{half_extents, center,
                   basis_from_quat(quat_from_axis_angle(
                       world_up, radians(degrees_about_up)))};
}

[[nodiscard]] bool boxes_overlap(const BoxPose& a, const BoxPose& b) noexcept {
    return box_separation(a, b).distance < 0.0F;
}

void test_shape_cast_wall() {
    const BoxPose moving = pose_at(Vec3{0.3F, 0.9F, 0.3F}, Vec3{});
    const BoxPose target =
        pose_at(Vec3{0.5F, 0.5F, 0.5F}, Vec3{0.0F, 0.0F, -4.0F});
    const BoxShapeCastHit hit = shape_cast_box(moving, Vec3{0.0F, 0.0F, -10.0F},
                                               target, test_tolerances, 1.0F);
    VOXEL_CHECK(hit.hit);
    VOXEL_CHECK(!hit.initial_overlap);
    const float expected = (4.0F - 0.5F - 0.3F - test_linear_slop) / 10.0F;
    VOXEL_CHECK(approx(hit.fraction, expected));
    VOXEL_CHECK(approx(hit.normal, Vec3{0.0F, 0.0F, 1.0F}));
    VOXEL_CHECK(hit.iterations <= 3);
    const BoxPose stopped =
        pose_at(moving.half_extents, Vec3{0.0F, 0.0F, -10.0F * hit.fraction});
    VOXEL_CHECK(
        approx(box_separation(stopped, target).distance, test_linear_slop));
}

void test_shape_cast_rotated_target() {
    const BoxPose moving = pose_at(Vec3{0.3F, 0.9F, 0.3F}, Vec3{});
    const BoxPose target =
        rotated_pose_at(Vec3{0.5F, 0.5F, 0.5F}, Vec3{0.0F, 0.0F, -4.0F}, 45.0F);
    const BoxShapeCastHit hit = shape_cast_box(moving, Vec3{0.0F, 0.0F, -10.0F},
                                               target, test_tolerances, 1.0F);
    VOXEL_CHECK(hit.hit);
    const float reach = 0.5F * std::sqrt(2.0F);
    const float expected = (4.0F - reach - 0.3F - test_linear_slop) / 10.0F;
    VOXEL_CHECK(approx(hit.fraction, expected, 1e-3F));
    VOXEL_CHECK(approx(hit.normal, Vec3{0.0F, 0.0F, 1.0F}, 1e-2F));
}

void test_shape_cast_grazing_miss() {
    const BoxPose moving = pose_at(Vec3{0.3F, 0.9F, 0.3F}, Vec3{});
    const BoxPose target =
        pose_at(Vec3{0.5F, 0.5F, 0.5F}, Vec3{1.0F, 0.0F, -4.0F});
    const BoxShapeCastHit hit = shape_cast_box(moving, Vec3{0.0F, 0.0F, -10.0F},
                                               target, test_tolerances, 1.0F);
    VOXEL_CHECK(!hit.hit);
}

void test_shape_cast_max_fraction() {
    const BoxPose moving = pose_at(Vec3{0.3F, 0.9F, 0.3F}, Vec3{});
    const BoxPose target =
        pose_at(Vec3{0.5F, 0.5F, 0.5F}, Vec3{0.0F, 0.0F, -20.0F});
    const BoxShapeCastHit near_miss = shape_cast_box(
        moving, Vec3{0.0F, 0.0F, -10.0F}, target, test_tolerances, 1.0F);
    VOXEL_CHECK(!near_miss.hit);
    const BoxShapeCastHit reached = shape_cast_box(
        moving, Vec3{0.0F, 0.0F, -30.0F}, target, test_tolerances, 1.0F);
    VOXEL_CHECK(reached.hit);
}

void test_shape_cast_touching_slide() {
    const BoxPose moving =
        pose_at(Vec3{0.3F, 0.9F, 0.3F}, Vec3{0.0F, 0.9F, 0.0F});
    const BoxPose floor =
        pose_at(Vec3{8.0F, 0.5F, 8.0F}, Vec3{0.0F, -0.5F, 0.0F});
    const BoxShapeCastHit hit = shape_cast_box(moving, Vec3{0.2F, 0.0F, 0.0F},
                                               floor, test_tolerances, 1.0F);
    VOXEL_CHECK(!hit.hit);
}

void test_shape_cast_touching_into_wall() {
    const BoxPose moving = pose_at(Vec3{0.3F, 0.9F, 0.3F}, Vec3{});
    const BoxPose wall =
        pose_at(Vec3{0.5F, 2.0F, 4.0F}, Vec3{0.8F, 0.0F, 0.0F});
    const BoxShapeCastHit into = shape_cast_box(moving, Vec3{0.2F, 0.0F, 0.0F},
                                                wall, test_tolerances, 1.0F);
    VOXEL_CHECK(into.hit);
    VOXEL_CHECK(into.initial_overlap);
    VOXEL_CHECK(approx(into.fraction, 0.0F));
    VOXEL_CHECK(approx(into.normal, Vec3{-1.0F, 0.0F, 0.0F}));

    const BoxShapeCastHit away = shape_cast_box(moving, Vec3{-0.2F, 0.0F, 0.0F},
                                                wall, test_tolerances, 1.0F);
    VOXEL_CHECK(!away.hit);
}

void test_shape_cast_deep_overlap() {
    const BoxPose moving = pose_at(Vec3{0.3F, 0.9F, 0.3F}, Vec3{});
    const BoxPose target =
        pose_at(Vec3{4.0F, 4.0F, 4.0F}, Vec3{0.1F, 0.0F, 0.0F});
    const BoxShapeCastHit hit = shape_cast_box(moving, Vec3{1.0F, 0.0F, 0.0F},
                                               target, test_tolerances, 1.0F);
    VOXEL_CHECK(hit.hit);
    VOXEL_CHECK(hit.initial_overlap);
    VOXEL_CHECK(approx(hit.fraction, 0.0F));
}

[[nodiscard]] float pseudo_random(std::uint32_t& state) noexcept {
    state = state * 1664525U + 1013904223U;
    return static_cast<float>(state >> 8U) / static_cast<float>(1U << 24U);
}

void test_shape_cast_against_brute_force() {
    constexpr std::uint32_t configurations = 2000;
    constexpr std::uint32_t samples = 2000;
    std::uint32_t state = 12345U;
    bool no_false_miss = true;
    bool no_overshoot = true;
    bool never_late = true;
    bool bounded_earliness = true;

    for (std::uint32_t i = 0; i < configurations; ++i) {
        const Vec3 moving_half{0.1F + pseudo_random(state) * 0.8F,
                               0.1F + pseudo_random(state) * 0.8F,
                               0.1F + pseudo_random(state) * 0.8F};
        const BoxPose moving = pose_at(moving_half, Vec3{});
        const Vec3 target_half{0.1F + pseudo_random(state) * 0.8F,
                               0.1F + pseudo_random(state) * 0.8F,
                               0.1F + pseudo_random(state) * 0.8F};
        const Vec3 target_center{pseudo_random(state) * 6.0F - 3.0F,
                                 pseudo_random(state) * 6.0F - 3.0F,
                                 pseudo_random(state) * 6.0F - 3.0F};
        const float spin =
            pseudo_random(state) < 0.5F ? 0.0F : pseudo_random(state) * 360.0F;
        const BoxPose target =
            rotated_pose_at(target_half, target_center, spin);
        const Vec3 translation{pseudo_random(state) * 8.0F - 4.0F,
                               pseudo_random(state) * 8.0F - 4.0F,
                               pseudo_random(state) * 8.0F - 4.0F};
        if (dot(translation, translation) <= 0.0F ||
            boxes_overlap(moving, target)) {
            continue;
        }

        const BoxShapeCastHit hit =
            shape_cast_box(moving, translation, target, test_tolerances, 1.0F);

        float first_overlap = std::numeric_limits<float>::max();
        for (std::uint32_t k = 0; k <= samples; ++k) {
            const float alpha =
                static_cast<float>(k) / static_cast<float>(samples);
            const BoxPose swept =
                BoxPose{moving.half_extents,
                        moving.center + translation * alpha, moving.basis};
            if (boxes_overlap(swept, target)) {
                first_overlap = alpha;
                break;
            }
        }

        const bool overlaps_somewhere =
            first_overlap <= std::numeric_limits<float>::max() * 0.5F;
        if (overlaps_somewhere && !hit.hit) {
            no_false_miss = false;
        }
        if (!hit.hit) {
            continue;
        }

        const BoxPose stopped =
            BoxPose{moving.half_extents,
                    moving.center + translation * hit.fraction, moving.basis};
        if (hit.fraction > 0.0F && boxes_overlap(stopped, target)) {
            no_overshoot = false;
        }
        if (overlaps_somewhere) {
            const float step = 1.0F / static_cast<float>(samples);
            if (hit.fraction > first_overlap + step) {
                never_late = false;
            }
            const float rate =
                -dot(translation, box_separation(stopped, target).axis);
            if (rate > 0.0F) {
                const float slack =
                    (std::sqrt(3.0F) * 1.25F * test_linear_slop) / rate + step;
                if (first_overlap - hit.fraction > slack) {
                    bounded_earliness = false;
                }
            }
        }
    }

    VOXEL_CHECK(no_false_miss);
    VOXEL_CHECK(no_overshoot);
    VOXEL_CHECK(never_late);
    VOXEL_CHECK(bounded_earliness);
}

void test_world_shape_cast() {
    PhysicsWorld world;
    const StaticBodyHandle fixed = world.create_static_body();
    StaticBody& wall = world.static_body(fixed);
    wall.set_position(Vec3{0.0F, 0.0F, -8.0F});
    wall.add_box(BoxShape{});

    const RigidBodyHandle rigid = world.create_rigid_body();
    RigidBody& target = world.rigid_body(rigid);
    target.set_position(Vec3{0.0F, 0.0F, -4.0F});
    target.add_box(BoxShape{});
    target.set_sleeping(true);

    ShapeCastQuery query{};
    query.half_extents = Vec3{0.3F, 0.9F, 0.3F};
    query.translation = Vec3{0.0F, 0.0F, -10.0F};
    const auto hit = world.shape_cast(query);
    VOXEL_CHECK(hit.has_value());
    if (hit) {
        VOXEL_CHECK(hit->rigid_body == rigid);
        VOXEL_CHECK(!hit->is_static());
        VOXEL_CHECK(hit->shape == 0);
        VOXEL_CHECK(approx(hit->normal, Vec3{0.0F, 0.0F, 1.0F}));
    }
    VOXEL_CHECK(world.rigid_body(rigid).sleeping());

    ShapeCastQuery excluded = query;
    excluded.exclude_rigid_body = rigid;
    const auto behind = world.shape_cast(excluded);
    VOXEL_CHECK(behind.has_value());
    if (behind) {
        VOXEL_CHECK(behind->is_static());
        VOXEL_CHECK(behind->static_body == fixed);
    }

    ShapeCastQuery degenerate = query;
    degenerate.translation = Vec3{};
    VOXEL_CHECK(!world.shape_cast(degenerate).has_value());
    degenerate.translation =
        Vec3{0.0F, 0.0F, -std::numeric_limits<float>::infinity()};
    VOXEL_CHECK(!world.shape_cast(degenerate).has_value());
}

void test_world_shape_cast_deterministic_tie() {
    const auto winner = [](bool first_created_first) {
        PhysicsWorld world;
        const RigidBodyHandle first = world.create_rigid_body();
        const RigidBodyHandle second = world.create_rigid_body();
        const RigidBodyHandle near = first_created_first ? first : second;
        const RigidBodyHandle far = first_created_first ? second : first;
        world.rigid_body(near).set_position(Vec3{0.0F, 0.0F, -4.0F});
        world.rigid_body(near).add_box(BoxShape{});
        world.rigid_body(far).set_position(Vec3{0.0F, 0.0F, -4.0F});
        world.rigid_body(far).add_box(BoxShape{});

        ShapeCastQuery query{};
        query.half_extents = Vec3{0.3F, 0.9F, 0.3F};
        query.translation = Vec3{0.0F, 0.0F, -10.0F};
        const auto hit = world.shape_cast(query);
        return hit ? hit->rigid_body : RigidBodyHandle{};
    };
    const RigidBodyHandle forward = winner(true);
    const RigidBodyHandle reversed = winner(false);
    VOXEL_CHECK(forward.valid());
    VOXEL_CHECK(forward.index == reversed.index);
}

void test_world_shape_overlap() {
    PhysicsWorld world;
    const StaticBodyHandle west = world.create_static_body();
    world.static_body(west).set_position(Vec3{-0.7F, 0.0F, 0.0F});
    world.static_body(west).add_box(BoxShape{});
    const StaticBodyHandle south = world.create_static_body();
    world.static_body(south).set_position(Vec3{0.0F, 0.0F, -0.7F});
    world.static_body(south).add_box(BoxShape{});

    ShapeOverlapQuery query{};
    query.half_extents = Vec3{0.3F, 0.3F, 0.3F};
    std::array<ShapeOverlapContact, 8> contacts{};
    const std::size_t count = world.shape_overlap(query, contacts);
    VOXEL_CHECK(count >= 2);

    bool ascending = true;
    bool positive_depths = true;
    for (std::size_t i = 0; i < count; ++i) {
        positive_depths = positive_depths && contacts[i].depth > 0.0F;
        if (i > 0 &&
            contacts[i - 1].static_body.index > contacts[i].static_body.index) {
            ascending = false;
        }
    }
    VOXEL_CHECK(ascending);
    VOXEL_CHECK(positive_depths);

    Vec3 recover{};
    for (std::uint32_t attempt = 0; attempt < 4; ++attempt) {
        Vec3 delta{};
        for (std::size_t i = 0; i < count; ++i) {
            const float depth =
                contacts[i].depth + dot(contacts[i].normal, recover + delta);
            if (depth > 0.0F) {
                delta = delta + contacts[i].normal * (depth * 0.4F);
            }
        }
        recover = recover + delta;
    }
    VOXEL_CHECK(recover.x > 0.0F);
    VOXEL_CHECK(recover.z > 0.0F);

    std::array<ShapeOverlapContact, 1> truncated{};
    VOXEL_CHECK(world.shape_overlap(query, truncated) == 1);
    VOXEL_CHECK(truncated[0].static_body == west);
}

} // namespace

void test_shape_cast() {
    test_shape_cast_wall();
    test_shape_cast_rotated_target();
    test_shape_cast_grazing_miss();
    test_shape_cast_max_fraction();
    test_shape_cast_touching_slide();
    test_shape_cast_touching_into_wall();
    test_shape_cast_deep_overlap();
    test_shape_cast_against_brute_force();
    test_world_shape_cast();
    test_world_shape_cast_deterministic_tie();
    test_world_shape_overlap();
}

} // namespace voxel::test
