#pragma once

#include "physics/contact.hpp"

#include <voxel/math.hpp>

namespace voxel {

struct BoxPose {
    Vec3 half_extents{};
    Vec3 center{};
    Basis basis{};
};

struct CollisionTolerances {
    float speculative_distance{0.02F};
    float linear_slop{0.005F};
};

[[nodiscard]] Aabb box_aabb(const BoxPose& box) noexcept;

void collide_boxes(const BoxPose& a, const BoxPose& b,
                   const CollisionTolerances& tolerances,
                   Manifold& manifold) noexcept;

} // namespace voxel
