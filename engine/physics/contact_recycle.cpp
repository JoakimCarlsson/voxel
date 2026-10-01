#include "physics/contact_recycle.hpp"

#include <algorithm>
#include <cmath>

namespace voxel {

namespace {

/**
 * @brief Transforms a world point into a pose's local space.
 * @param pose Box pose.
 * @param world World-space point.
 * @return Local-space point.
 */
[[nodiscard]] Vec3 to_local(const BoxPose& pose, Vec3 world) noexcept {
    return transposed(pose.basis) * (world - pose.center);
}

/**
 * @brief Transforms a local point into world space.
 * @param pose Box pose.
 * @param local Local-space point.
 * @return World-space point.
 */
[[nodiscard]] Vec3 to_world(const BoxPose& pose, Vec3 local) noexcept {
    return pose.center + pose.basis * local;
}

/**
 * @brief Computes a cross product with every term added, as used for a
 * conservative arc bound.
 * @param a Left operand.
 * @param b Right operand.
 * @return Cross product with additive terms.
 */
[[nodiscard]] Vec3 modified_cross(Vec3 a, Vec3 b) noexcept {
    return {a.y * b.z + a.z * b.y, a.z * b.x + a.x * b.z,
            a.x * b.y + a.y * b.x};
}

/**
 * @brief Measures how close two orientations are.
 * @param current Current rotation.
 * @param cached Cached rotation.
 * @return Squared dot product, one when identical.
 */
[[nodiscard]] float rotation_closeness(Quat current, Quat cached) noexcept {
    const float cosine = dot(current, cached);
    return cosine * cosine;
}

} // namespace

void cache_contact(Contact& contact, const ContactPoses& poses) noexcept {
    Manifold& manifold = contact.manifold;
    contact.cache.valid = manifold.point_count > 0;
    if (!contact.cache.valid) {
        return;
    }
    contact.cache.rotation_a = quat_from_basis(poses.a.basis);
    contact.cache.rotation_b = quat_from_basis(poses.b.basis);
    contact.cache.relative_pose =
        Transform{transposed(poses.a.basis) * poses.b.basis,
                  to_local(poses.a, poses.b.center)};
    manifold.local_normal = to_local(poses.a, poses.a.center + manifold.normal);

    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        ManifoldPoint& point = manifold.points[i];
        point.local_a = to_local(poses.a, point.point);
        point.local_b = to_local(poses.b, point.point);
        point.cached_separation = point.separation;
    }
}

bool try_recycle_contact(Contact& contact, const ContactPoses& poses,
                         const CollisionTolerances& tolerances) noexcept {
    if (!contact.cache.valid || contact.manifold.point_count == 0) {
        return false;
    }

    const Quat rotation_a = quat_from_basis(poses.a.basis);
    const Quat rotation_b = quat_from_basis(poses.b.basis);
    const float angular =
        std::min(rotation_closeness(rotation_a, contact.cache.rotation_a),
                 rotation_closeness(rotation_b, contact.cache.rotation_b));
    if (angular < recycle_angular_distance) {
        return false;
    }

    const float tolerance = recycle_distance_scale * tolerances.linear_slop;
    const Vec3 relative = to_local(poses.a, poses.b.center);
    const Vec3 drift = relative - contact.cache.relative_pose.origin;
    const float distance_squared = dot(drift, drift);
    if (distance_squared >= tolerance * tolerance) {
        return false;
    }

    const float slack = tolerance - std::sqrt(distance_squared);
    const Basis relative_rotation =
        transposed(contact.cache.relative_pose.basis) *
        (transposed(poses.a.basis) * poses.b.basis);
    const Quat turn = quat_from_basis(relative_rotation);
    const Vec3 extent = max(poses.a.half_extents, poses.b.half_extents);
    const Vec3 arc = modified_cross(abs(Vec3{turn.x, turn.y, turn.z}), extent);
    if (4.0F * dot(arc, arc) >= slack * slack) {
        return false;
    }

    Manifold& manifold = contact.manifold;
    const Vec3 normal = normalize(poses.a.basis * manifold.local_normal);
    manifold.normal = normal;
    manifold.separating_axis = normal;
    for (std::uint32_t i = 0; i < manifold.point_count; ++i) {
        ManifoldPoint& point = manifold.points[i];
        const Vec3 world_a = to_world(poses.a, point.local_a);
        const Vec3 world_b = to_world(poses.b, point.local_b);
        point.separation =
            point.cached_separation + dot(world_b - world_a, normal);
        point.point = (world_a + world_b) * 0.5F;
        point.persisted = true;
    }
    return true;
}

} // namespace voxel
