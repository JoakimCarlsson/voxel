#pragma once

#include "physics/box_collision.hpp"

#include <cstdint>
#include <voxel/shape_cast.hpp>

namespace voxel {

struct BoxShapeCastHit {
    Vec3 position{};
    Vec3 normal{};
    float fraction{};
    std::uint32_t iterations{};
    bool initial_overlap{};
    bool hit{};
};

[[nodiscard]] BoxShapeCastHit
shape_cast_box(const BoxPose& moving, Vec3 translation, const BoxPose& target,
               const CollisionTolerances& tolerances,
               float max_fraction) noexcept;

} // namespace voxel
