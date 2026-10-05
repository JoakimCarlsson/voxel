#include "physics/physics_bridge.hpp"

#include <stdexcept>
#include <voxel/static_body.hpp>

namespace voxel {

ShapeIndex StaticBody::add_box(const BoxShape& shape) {
    PhysicsStaticState state{};
    ShapeIndex index{};
    BoxShape stored{};
    PhysicsBodyAccess::throw_if_failed(voxel_physics_static_add_box(
        world_, handle_, &shape, &state, &index, &stored));
    PhysicsBodyAccess::append_shape(*this, stored);
    PhysicsBodyAccess::load(*this, state);
    return index;
}

void StaticBody::remove_shape(ShapeIndex index) {
    PhysicsBodyAccess::edit(*this, voxel_physics_static_remove_shape, index);
    PhysicsBodyAccess::erase_shape(*this, index);
}

void StaticBody::clear_shapes() noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_static_clear_shapes);
    PhysicsBodyAccess::clear_shapes(*this);
}

const BoxShape& StaticBody::box(ShapeIndex index) const {
    if (index >= shapes_.size()) {
        throw std::out_of_range{"Shape index is outside the body"};
    }
    return shapes_[index];
}

void StaticBody::set_transform(const Transform& transform) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_static_set_transform,
                             transform);
}

void StaticBody::set_position(Vec3 position) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_static_set_position,
                             position);
}

void StaticBody::set_rotation(Quat rotation) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_static_set_rotation,
                             rotation);
}

void StaticBody::set_simulated(bool simulated) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_static_set_simulated,
                             simulated);
}

void StaticBody::set_kinematic(bool kinematic) noexcept {
    PhysicsBodyAccess::tweak(*this, voxel_physics_static_set_kinematic,
                             kinematic);
}

void PhysicsBodyAccess::load(StaticBody& body,
                             const PhysicsStaticState& state) noexcept {
    body.transform_ = state.transform;
    body.rotation_ = state.rotation;
    body.linear_velocity_ = state.linear_velocity;
    body.angular_velocity_ = state.angular_velocity;
    body.simulated_ = (state.flags & static_flag_simulated) != 0;
    body.kinematic_ = (state.flags & static_flag_kinematic) != 0;
}

} // namespace voxel
