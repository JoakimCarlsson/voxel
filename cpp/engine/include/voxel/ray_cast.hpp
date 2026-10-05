#pragma once

#include <voxel/box_shape.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief A ray from an origin along a translation whose length is the ray
 * length. */
struct RayCastQuery {
    Vec3 origin{};
    Vec3 translation{};
};

/** @brief The nearest shape a ray hit, as a fraction of the query translation.
 */
struct RayCastHit {
    RigidBodyHandle rigid_body{};
    StaticBodyHandle static_body{};
    ShapeIndex shape{};
    Vec3 position{};
    Vec3 normal{};
    float fraction{};

    /** @return True when the hit shape belongs to a static body. */
    [[nodiscard]] bool is_static() const noexcept {
        return static_body.valid();
    }

    /** @return The distance from the query origin to the hit. */
    [[nodiscard]] float distance(const RayCastQuery& query) const noexcept {
        return length(query.translation) * fraction;
    }
};

} // namespace voxel
