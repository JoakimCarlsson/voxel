#include "physics/body_access.hpp"
#include "physics/mass_properties.hpp"

#include <algorithm>
#include <stdexcept>
#include <voxel/rigid_body.hpp>

namespace voxel {

namespace {

/**
 * @brief Raises a box half extents to the minimum supported size.
 * @param shape Box to clamp.
 * @return Copy with every half extent at least min_box_half_extent.
 */
[[nodiscard]] BoxShape clamped(const BoxShape& shape) noexcept {
    BoxShape result = shape;
    result.half_extents =
        max(result.half_extents, Vec3{min_box_half_extent, min_box_half_extent,
                                      min_box_half_extent});
    return result;
}

} // namespace

ShapeIndex RigidBody::add_box(const BoxShape& shape) {
    shapes_.push_back(clamped(shape));
    ++shape_generation_;
    wake();
    return static_cast<ShapeIndex>(shapes_.size() - 1);
}

void RigidBody::remove_shape(ShapeIndex index) {
    if (index >= shapes_.size()) {
        throw std::out_of_range{"Shape index is outside the body"};
    }
    shapes_.erase(shapes_.begin() + static_cast<std::ptrdiff_t>(index));
    ++shape_generation_;
    wake();
}

void RigidBody::clear_shapes() noexcept {
    shapes_.clear();
    ++shape_generation_;
    wake();
}

const BoxShape& RigidBody::box(ShapeIndex index) const {
    if (index >= shapes_.size()) {
        throw std::out_of_range{"Shape index is outside the body"};
    }
    return shapes_[index];
}

void RigidBody::set_transform(const Transform& transform) noexcept {
    rotation_ = quat_from_basis(transform.basis);
    transform_ = Transform{basis_from_quat(rotation_), transform.origin};
    PhysicsWorldAccess::refresh_world_inertia(*this);
    wake();
}

void RigidBody::set_position(Vec3 position) noexcept {
    transform_.origin = position;
    wake();
}

void RigidBody::set_rotation(Quat rotation) noexcept {
    rotation_ = normalize(rotation);
    transform_.basis = basis_from_quat(rotation_);
    PhysicsWorldAccess::refresh_world_inertia(*this);
    wake();
}

void RigidBody::set_linear_velocity(Vec3 velocity) noexcept {
    linear_velocity_ = velocity;
    wake();
}

void RigidBody::set_angular_velocity(Vec3 velocity) noexcept {
    angular_velocity_ = velocity;
    wake();
}

Vec3 RigidBody::velocity_at_position(Vec3 world_position) const noexcept {
    return linear_velocity_ +
           cross(angular_velocity_, world_position - world_center_of_mass());
}

void RigidBody::set_mass(float kilograms) {
    if (!(kilograms > 0.0F)) {
        throw std::invalid_argument{"Rigid body mass must be positive"};
    }
    mass_override_ = kilograms;
    mass_generation_ = 0;
    wake();
}

void RigidBody::reset_mass_properties() noexcept {
    mass_override_ = 0.0F;
    mass_generation_ = 0;
    wake();
}

void RigidBody::set_linear_damp(float damp) noexcept {
    linear_damp_ = std::max(damp, 0.0F);
}

void RigidBody::set_angular_damp(float damp) noexcept {
    angular_damp_ = std::max(damp, 0.0F);
}

void RigidBody::apply_central_impulse(Vec3 impulse) noexcept {
    linear_velocity_ = linear_velocity_ + impulse * inverse_mass_;
    wake();
}

void RigidBody::apply_impulse(Vec3 impulse, Vec3 world_position) noexcept {
    linear_velocity_ = linear_velocity_ + impulse * inverse_mass_;
    angular_velocity_ =
        angular_velocity_ +
        inverse_inertia_world_ *
            cross(world_position - world_center_of_mass(), impulse);
    wake();
}

void RigidBody::apply_torque_impulse(Vec3 impulse) noexcept {
    angular_velocity_ = angular_velocity_ + inverse_inertia_world_ * impulse;
    wake();
}

void RigidBody::apply_central_force(Vec3 force) noexcept {
    applied_force_ = applied_force_ + force;
    wake();
}

void RigidBody::apply_force(Vec3 force, Vec3 world_position) noexcept {
    applied_force_ = applied_force_ + force;
    applied_torque_ =
        applied_torque_ + cross(world_position - world_center_of_mass(), force);
    wake();
}

void RigidBody::apply_torque(Vec3 torque) noexcept {
    applied_torque_ = applied_torque_ + torque;
    wake();
}

void RigidBody::set_constant_force(Vec3 force) noexcept {
    constant_force_ = force;
    wake();
}

void RigidBody::set_constant_torque(Vec3 torque) noexcept {
    constant_torque_ = torque;
    wake();
}

void RigidBody::set_simulated(bool simulated) noexcept {
    if (simulated_ == simulated) {
        return;
    }
    simulated_ = simulated;
    ++shape_generation_;
    notify();
}

void RigidBody::set_can_sleep(bool can_sleep) noexcept {
    can_sleep_ = can_sleep;
    if (!can_sleep) {
        wake();
    }
}

void RigidBody::set_sleeping(bool sleeping) noexcept {
    if (sleeping) {
        sleeping_ = true;
        linear_velocity_ = Vec3{};
        angular_velocity_ = Vec3{};
        notify();
    } else {
        wake();
    }
}

void RigidBody::wake() noexcept {
    sleeping_ = false;
    sleep_time_ = 0.0F;
    notify();
}

void RigidBody::notify() noexcept {
    if (change_log_ != nullptr && !logged_) {
        logged_ = true;
        change_log_->push_back(slot_);
    }
}

void PhysicsWorldAccess::refresh_mass_properties(RigidBody& body) {
    if (body.mass_generation_ == body.shape_generation_) {
        return;
    }
    const MassProperties properties = compute_mass_properties(body.shapes_);
    body.collidable_ = properties.valid;
    body.center_of_mass_ = properties.center;
    body.min_extent_ = properties.min_extent;
    body.max_extent_ = properties.max_extent;
    if (body.mass_override_ > 0.0F) {
        const float scale = body.mass_override_ / properties.mass;
        body.mass_ = body.mass_override_;
        body.inertia_ = properties.inertia * scale;
    } else {
        body.mass_ = properties.mass;
        body.inertia_ = properties.inertia;
    }
    body.inverse_mass_ = 1.0F / body.mass_;
    body.inverse_inertia_local_ = inverse(body.inertia_);
    body.mass_generation_ = body.shape_generation_;
    refresh_world_inertia(body);
}

void PhysicsWorldAccess::refresh_world_inertia(RigidBody& body) noexcept {
    const Basis& rotation = body.transform_.basis;
    body.inverse_inertia_world_ =
        rotation * body.inverse_inertia_local_ * transposed(rotation);
}

void PhysicsWorldAccess::set_pose(RigidBody& body, Vec3 center_of_mass_world,
                                  Quat rotation) noexcept {
    body.rotation_ = rotation;
    body.transform_.basis = basis_from_quat(rotation);
    body.transform_.origin =
        center_of_mass_world - body.transform_.basis * body.center_of_mass_;
    refresh_world_inertia(body);
}

void PhysicsWorldAccess::clear_applied_forces(RigidBody& body) noexcept {
    body.applied_force_ = Vec3{};
    body.applied_torque_ = Vec3{};
}

} // namespace voxel
