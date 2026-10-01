#pragma once

#include "physics/box_collision.hpp"
#include "physics/contact.hpp"

namespace voxel {

inline constexpr float recycle_distance_scale = 10.0F;
inline constexpr float recycle_angular_distance = 0.99240388F;

/** World poses of both boxes of a contact. */
struct ContactPoses {
    BoxPose a;
    BoxPose b;
};

/**
 * @brief Caches the poses and local manifold data so the contact can be
 * recycled later.
 * @param contact Contact to update; its cache is invalidated when it has no
 * points.
 * @param poses Current poses of both boxes.
 */
void cache_contact(Contact& contact, const ContactPoses& poses) noexcept;
/**
 * @brief Reuses the previous manifold when the boxes moved less than the
 * recycle tolerance.
 * @param contact Contact whose manifold is refreshed on success.
 * @param poses Current poses of both boxes.
 * @param tolerances Collision tolerances.
 * @return True when the manifold was recycled, false when it must be rebuilt.
 */
[[nodiscard]] bool
try_recycle_contact(Contact& contact, const ContactPoses& poses,
                    const CollisionTolerances& tolerances) noexcept;

} // namespace voxel
