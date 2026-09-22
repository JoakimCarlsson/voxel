#include <cmath>
#include <stdexcept>
#include <voxel/static_body.hpp>

namespace voxel {

ShapeIndex StaticBody::add_box(const BoxShape& shape) {
    BoxShape stored = shape;
    stored.half_extents =
        max(stored.half_extents, Vec3{min_box_half_extent, min_box_half_extent,
                                      min_box_half_extent});
    shapes_.push_back(stored);
    ++shape_generation_;
    return static_cast<ShapeIndex>(shapes_.size() - 1);
}

void StaticBody::remove_shape(ShapeIndex index) {
    if (index >= shapes_.size()) {
        throw std::out_of_range{"Shape index is outside the body"};
    }
    shapes_.erase(shapes_.begin() + static_cast<std::ptrdiff_t>(index));
    ++shape_generation_;
}

void StaticBody::clear_shapes() noexcept {
    shapes_.clear();
    ++shape_generation_;
}

const BoxShape& StaticBody::box(ShapeIndex index) const {
    if (index >= shapes_.size()) {
        throw std::out_of_range{"Shape index is outside the body"};
    }
    return shapes_[index];
}

void StaticBody::set_transform(const Transform& transform) noexcept {
    const Quat rotation = quat_from_basis(transform.basis);
    set_pose(Transform{basis_from_quat(rotation), transform.origin}, rotation);
}

void StaticBody::set_position(Vec3 position) noexcept {
    set_pose(Transform{transform_.basis, position}, rotation_);
}

void StaticBody::set_rotation(Quat rotation) noexcept {
    const Quat normalized = normalize(rotation);
    set_pose(Transform{basis_from_quat(normalized), transform_.origin},
             normalized);
}

void StaticBody::set_pose(const Transform& transform, Quat rotation) noexcept {
    transform_ = transform;
    rotation_ = rotation;
    if (kinematic_ && simulated_ && !teleport_) {
        return;
    }
    stepped_position_ = transform.origin;
    stepped_rotation_ = rotation;
    linear_velocity_ = Vec3{};
    angular_velocity_ = Vec3{};
    ++shape_generation_;
}

void StaticBody::advance_kinematic(float inverse_step_seconds) noexcept {
    teleport_ = false;
    linear_velocity_ =
        (transform_.origin - stepped_position_) * inverse_step_seconds;
    Quat delta = rotation_ * conjugate(stepped_rotation_);
    if (delta.w < 0.0F) {
        delta = Quat{-delta.x, -delta.y, -delta.z, -delta.w};
    }
    const Vec3 axis{delta.x, delta.y, delta.z};
    const float sine = length(axis);
    angular_velocity_ = sine > 0.0F ? axis * (2.0F * std::atan2(sine, delta.w) /
                                              sine * inverse_step_seconds)
                                    : Vec3{};
    stepped_position_ = transform_.origin;
    stepped_rotation_ = rotation_;
}

void StaticBody::set_simulated(bool simulated) noexcept {
    if (simulated_ == simulated) {
        return;
    }
    simulated_ = simulated;
    teleport_ = kinematic_;
    stepped_position_ = transform_.origin;
    stepped_rotation_ = rotation_;
    linear_velocity_ = Vec3{};
    angular_velocity_ = Vec3{};
    ++shape_generation_;
}

void StaticBody::set_kinematic(bool kinematic) noexcept {
    if (kinematic_ == kinematic) {
        return;
    }
    kinematic_ = kinematic;
    teleport_ = kinematic;
    stepped_position_ = transform_.origin;
    stepped_rotation_ = rotation_;
    linear_velocity_ = Vec3{};
    angular_velocity_ = Vec3{};
    ++shape_generation_;
}

} // namespace voxel
