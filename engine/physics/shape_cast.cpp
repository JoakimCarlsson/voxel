#include "physics/shape_cast.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

namespace voxel {

namespace {

constexpr std::uint32_t max_advancement_iterations = 20;
constexpr float approach_tolerance = 1e-4F;

[[nodiscard]] BoxPose advanced(const BoxPose& moving, Vec3 translation,
                               float fraction) noexcept {
    BoxPose pose = moving;
    pose.center = moving.center + translation * fraction;
    return pose;
}

[[nodiscard]] float support_offset(const BoxPose& box, Vec3 n) noexcept {
    return std::fabs(dot(n, box.basis.x)) * box.half_extents.x +
           std::fabs(dot(n, box.basis.y)) * box.half_extents.y +
           std::fabs(dot(n, box.basis.z)) * box.half_extents.z;
}

void resolve_contact(const BoxPose& moving, const BoxPose& target,
                     const CollisionTolerances& tolerances, Vec3 axis,
                     BoxShapeCastHit& hit) noexcept {
    Manifold manifold{};
    collide_boxes(moving, target, tolerances, manifold);
    std::uint32_t deepest = manifold.point_count;
    float deepest_separation = std::numeric_limits<float>::max();
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        if (manifold.points[i].separation < deepest_separation) {
            deepest_separation = manifold.points[i].separation;
            deepest = i;
        }
    }
    if (deepest < manifold.point_count) {
        hit.position = manifold.points[deepest].point;
        hit.normal = -manifold.normal;
        return;
    }
    hit.position = moving.center + axis * support_offset(moving, axis);
    hit.normal = -axis;
}

} // namespace

BoxShapeCastHit shape_cast_box(const BoxPose& moving, Vec3 translation,
                               const BoxPose& target,
                               const CollisionTolerances& tolerances,
                               float max_fraction) noexcept {
    const float target_distance = std::max(tolerances.linear_slop, 0.0F);
    const float tolerance = 0.25F * tolerances.linear_slop;
    const float approach_epsilon = approach_tolerance * length(translation);

    BoxShapeCastHit hit{};
    float fraction = 0.0F;
    BoxPose pose = moving;
    Vec3 axis{};

    for (std::uint32_t iteration = 0; iteration < max_advancement_iterations;
         ++iteration) {
        hit.iterations = iteration + 1;
        pose = advanced(moving, translation, fraction);
        const BoxSeparation separation = box_separation(pose, target);
        axis = separation.axis;
        const float denominator = -dot(translation, axis);

        if (separation.distance < target_distance + tolerance) {
            if (iteration == 0) {
                if (denominator >= -approach_epsilon) {
                    return hit;
                }
                hit.initial_overlap = true;
            }
            hit.fraction = fraction;
            hit.hit = true;
            resolve_contact(pose, target, tolerances, axis, hit);
            return hit;
        }

        if (denominator >= 0.0F) {
            return hit;
        }

        fraction += (target_distance - separation.distance) / denominator;
        if (fraction >= max_fraction) {
            return hit;
        }
    }

    hit.fraction = fraction;
    hit.hit = true;
    resolve_contact(pose, target, tolerances, axis, hit);
    return hit;
}

} // namespace voxel
