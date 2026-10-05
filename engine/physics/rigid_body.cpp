#include "physics/physics_bridge.hpp"

#include <stdexcept>
#include <voxel/rigid_body.hpp>

namespace voxel {

ShapeIndex RigidBody::add_box(const BoxShape& shape) {
    PhysicsRigidState state{};
    ShapeIndex index{};
    BoxShape stored{};
    PhysicsBodyAccess::throw_if_failed(voxel_physics_rigid_add_box(
        world_, handle_, &shape, &state, &index, &stored));
    PhysicsBodyAccess::append_shape(*this, stored);
    PhysicsBodyAccess::load(*this, state);
    return index;
}

void RigidBody::remove_shape(ShapeIndex index) {
    PhysicsBodyAccess::edit(*this, voxel_physics_rigid_remove_shape, index);
    PhysicsBodyAccess::erase_shape(*this, index);
}

void RigidBody::clear_shapes() noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_clear_shapes);
    PhysicsBodyAccess::clear_shapes(*this);
}

const BoxShape& RigidBody::box(ShapeIndex index) const {
    if (index >= shapes_.size()) {
        throw std::out_of_range{"Shape index is outside the body"};
    }
    return shapes_[index];
}

void RigidBody::set_transform(const Transform& transform) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_transform,
                             transform);
}

void RigidBody::set_position(Vec3 position) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_position, position);
}

void RigidBody::set_rotation(Quat rotation) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_rotation, rotation);
}

void RigidBody::set_linear_velocity(Vec3 velocity) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_linear_velocity,
                             velocity);
}

void RigidBody::set_angular_velocity(Vec3 velocity) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_angular_velocity,
                             velocity);
}

Vec3 RigidBody::velocity_at_position(Vec3 world_position) const noexcept {
    return linear_velocity_ +
           cross(angular_velocity_, world_position - world_center_of_mass());
}

void RigidBody::set_mass(float kilograms) {
    PhysicsBodyAccess::edit(*this, voxel_physics_rigid_set_mass, kilograms);
}

void RigidBody::reset_mass_properties() noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_reset_mass_properties);
}

void RigidBody::set_gravity_scale(float scale) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_gravity_scale,
                             scale);
}

void RigidBody::set_linear_damp(float damp) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_linear_damp, damp);
}

void RigidBody::set_angular_damp(float damp) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_angular_damp, damp);
}

void RigidBody::apply_central_impulse(Vec3 impulse) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_apply_central_impulse,
                             impulse);
}

void RigidBody::apply_impulse(Vec3 impulse, Vec3 world_position) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_apply_impulse, impulse,
                             world_position);
}

void RigidBody::apply_torque_impulse(Vec3 impulse) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_apply_torque_impulse,
                             impulse);
}

void RigidBody::apply_central_force(Vec3 force) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_apply_central_force,
                             force);
}

void RigidBody::apply_force(Vec3 force, Vec3 world_position) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_apply_force, force,
                             world_position);
}

void RigidBody::apply_torque(Vec3 torque) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_apply_torque, torque);
}

void RigidBody::set_constant_force(Vec3 force) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_constant_force,
                             force);
}

void RigidBody::set_constant_torque(Vec3 torque) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_constant_torque,
                             torque);
}

void RigidBody::set_simulated(bool simulated) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_simulated,
                             simulated);
}

void RigidBody::set_bullet(bool bullet) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_bullet, bullet);
}

void RigidBody::set_can_sleep(bool can_sleep) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_can_sleep,
                             can_sleep);
}

void RigidBody::set_sleeping(bool sleeping) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_rigid_set_sleeping, sleeping);
}

void PhysicsBodyAccess::load(RigidBody& body,
                             const PhysicsRigidState& state) noexcept {
    body.transform_ = state.transform;
    body.rotation_ = state.rotation;
    body.linear_velocity_ = state.linear_velocity;
    body.angular_velocity_ = state.angular_velocity;
    body.mass_ = state.mass;
    body.inverse_mass_ = state.inverse_mass;
    body.center_of_mass_ = state.center_of_mass;
    body.inertia_ = state.inertia;
    body.inverse_inertia_world_ = state.inverse_inertia_world;
    body.simulated_ = (state.flags & rigid_flag_simulated) != 0;
    body.can_sleep_ = (state.flags & rigid_flag_can_sleep) != 0;
    body.bullet_ = (state.flags & rigid_flag_bullet) != 0;
    body.sleeping_ = (state.flags & rigid_flag_sleeping) != 0;
    body.island_ = state.island;
    body.sleep_velocity_ = state.sleep_velocity;
    body.gravity_scale_ = state.gravity_scale;
    body.linear_damp_ = state.linear_damp;
    body.angular_damp_ = state.angular_damp;
    body.constant_force_ = state.constant_force;
    body.constant_torque_ = state.constant_torque;
}

} // namespace voxel
