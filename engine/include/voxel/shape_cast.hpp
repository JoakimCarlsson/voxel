#pragma once

#include <voxel/box_shape.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

struct ShapeCastQuery {
    Vec3 half_extents{0.5F, 0.5F, 0.5F};
    Transform from{};
    Vec3 translation{};
    float max_fraction{1.0F};
    RigidBodyHandle exclude_rigid_body{};
    StaticBodyHandle exclude_static_body{};
};

struct ShapeCastHit {
    RigidBodyHandle rigid_body{};
    StaticBodyHandle static_body{};
    ShapeIndex shape{};
    Vec3 position{};
    Vec3 normal{};
    float fraction{};
    bool initial_overlap{};

    [[nodiscard]] bool is_static() const noexcept {
        return static_body.valid();
    }

    [[nodiscard]] float distance(const ShapeCastQuery& query) const noexcept {
        return length(query.translation) * fraction;
    }
};

struct ShapeOverlapQuery {
    Vec3 half_extents{0.5F, 0.5F, 0.5F};
    Transform at{};
    RigidBodyHandle exclude_rigid_body{};
    StaticBodyHandle exclude_static_body{};
};

struct ShapeOverlapContact {
    RigidBodyHandle rigid_body{};
    StaticBodyHandle static_body{};
    ShapeIndex shape{};
    Vec3 position{};
    Vec3 normal{};
    float depth{};

    [[nodiscard]] bool is_static() const noexcept {
        return static_body.valid();
    }
};

} // namespace voxel
