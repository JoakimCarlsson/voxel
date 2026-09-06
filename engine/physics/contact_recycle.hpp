#pragma once

#include "physics/box_collision.hpp"
#include "physics/contact.hpp"

namespace voxel {

inline constexpr float recycle_distance_scale = 10.0F;
inline constexpr float recycle_angular_distance = 0.99240388F;

struct ContactPoses {
    BoxPose a;
    BoxPose b;
};

void cache_contact(Contact& contact, const ContactPoses& poses) noexcept;
[[nodiscard]] bool
try_recycle_contact(Contact& contact, const ContactPoses& poses,
                    const CollisionTolerances& tolerances) noexcept;

} // namespace voxel
