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
    rotation_ = quat_from_basis(transform.basis);
    transform_ = Transform{basis_from_quat(rotation_), transform.origin};
    ++shape_generation_;
}

void StaticBody::set_position(Vec3 position) noexcept {
    transform_.origin = position;
    ++shape_generation_;
}

void StaticBody::set_rotation(Quat rotation) noexcept {
    rotation_ = normalize(rotation);
    transform_.basis = basis_from_quat(rotation_);
    ++shape_generation_;
}

void StaticBody::set_simulated(bool simulated) noexcept {
    if (simulated_ == simulated) {
        return;
    }
    simulated_ = simulated;
    ++shape_generation_;
}

} // namespace voxel
