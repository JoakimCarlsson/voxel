#pragma once

#include <voxel/box_shape.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief A box swept along a translation. */
struct ShapeCastQuery {
    Vec3 half_extents{0.5F, 0.5F, 0.5F};
    Transform from{};
    Vec3 translation{};
    float max_fraction{1.0F};
    RigidBodyHandle exclude_rigid_body{};
    StaticBodyHandle exclude_static_body{};
};

/** @brief The first contact found by a shape cast. */
struct ShapeCastHit {
    RigidBodyHandle rigid_body{};
    StaticBodyHandle static_body{};
    ShapeIndex shape{};
    Vec3 position{};
    Vec3 normal{};
    float fraction{};
    bool initial_overlap{};

    /** @brief Reports whether the hit shape belongs to a static body. */
    [[nodiscard]] bool is_static() const noexcept {
        return static_body.valid();
    }

    /**
     * @brief Converts the hit fraction to a distance in meters.
     * @param query The query that produced this hit.
     * @return The travelled length along the query translation.
     */
    [[nodiscard]] float distance(const ShapeCastQuery& query) const noexcept {
        return length(query.translation) * fraction;
    }
};

/** @brief A box tested for overlap at a fixed pose. */
struct ShapeOverlapQuery {
    Vec3 half_extents{0.5F, 0.5F, 0.5F};
    Transform at{};
    RigidBodyHandle exclude_rigid_body{};
    StaticBodyHandle exclude_static_body{};
};

/** @brief One shape overlapping an overlap query. */
struct ShapeOverlapContact {
    RigidBodyHandle rigid_body{};
    StaticBodyHandle static_body{};
    ShapeIndex shape{};
    Vec3 position{};
    Vec3 normal{};
    float depth{};

    /** @brief Reports whether the overlapped shape belongs to a static body. */
    [[nodiscard]] bool is_static() const noexcept {
        return static_body.valid();
    }
};

} // namespace voxel
