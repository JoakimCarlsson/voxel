#pragma once

#include "physics/box_collision.hpp"

#include <voxel/ray_cast.hpp>

namespace voxel {

struct BoxRayCastHit {
    Vec3 position{};
    Vec3 normal{};
    float fraction{};
    bool hit{};
};

[[nodiscard]] BoxRayCastHit ray_cast_box(const RayCastQuery& query,
                                         const BoxPose& box,
                                         float max_fraction) noexcept;

} // namespace voxel
