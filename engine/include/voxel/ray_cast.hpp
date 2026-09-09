#pragma once

#include <voxel/box_shape.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct RayCastQuery {
    Vec3 origin{};
    Vec3 translation{};
};

struct RayCastHit {
    RigidBodyHandle rigid_body{};
    StaticBodyHandle static_body{};
    ShapeIndex shape{};
    Vec3 position{};
    Vec3 normal{};
    float fraction{};

    [[nodiscard]] bool is_static() const noexcept {
        return static_body.valid();
    }

    [[nodiscard]] float distance(const RayCastQuery& query) const noexcept {
        return length(query.translation) * fraction;
    }
};

} // namespace voxel
