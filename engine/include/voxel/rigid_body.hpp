#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/box_shape.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

class RigidBody final {
  public:
    ShapeIndex add_box(const BoxShape& shape);
    void remove_shape(ShapeIndex index);
    void clear_shapes() noexcept;
    [[nodiscard]] std::size_t shape_count() const noexcept {
        return shapes_.size();
    }
    [[nodiscard]] const BoxShape& box(ShapeIndex index) const;
    [[nodiscard]] std::span<const BoxShape> boxes() const noexcept {
        return shapes_;
    }

    void set_transform(const Transform& transform) noexcept;
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    void set_position(Vec3 position) noexcept;
    [[nodiscard]] Vec3 position() const noexcept {
        return transform_.origin;
    }
    void set_rotation(Quat rotation) noexcept;
    [[nodiscard]] Quat rotation() const noexcept {
        return rotation_;
    }

    void set_linear_velocity(Vec3 velocity) noexcept;
    [[nodiscard]] Vec3 linear_velocity() const noexcept {
        return linear_velocity_;
    }
    void set_angular_velocity(Vec3 velocity) noexcept;
    [[nodiscard]] Vec3 angular_velocity() const noexcept {
        return angular_velocity_;
    }
    [[nodiscard]] Vec3 velocity_at_position(Vec3 world_position) const noexcept;

    void set_mass(float kilograms);
    void reset_mass_properties() noexcept;
    [[nodiscard]] float mass() const noexcept {
        return mass_;
    }
    [[nodiscard]] float inverse_mass() const noexcept {
        return inverse_mass_;
    }
    [[nodiscard]] Vec3 center_of_mass() const noexcept {
        return center_of_mass_;
    }
    [[nodiscard]] Vec3 world_center_of_mass() const noexcept {
        return transform_point(transform_, center_of_mass_);
    }
    [[nodiscard]] const Basis& inertia() const noexcept {
        return inertia_;
    }
    [[nodiscard]] const Basis& inverse_inertia_world() const noexcept {
        return inverse_inertia_world_;
    }

    void set_gravity_scale(float scale) noexcept {
        gravity_scale_ = scale;
    }
    [[nodiscard]] float gravity_scale() const noexcept {
        return gravity_scale_;
    }
    void set_linear_damp(float damp) noexcept;
    [[nodiscard]] float linear_damp() const noexcept {
        return linear_damp_;
    }
    void set_angular_damp(float damp) noexcept;
    [[nodiscard]] float angular_damp() const noexcept {
        return angular_damp_;
    }

    void apply_central_impulse(Vec3 impulse) noexcept;
    void apply_impulse(Vec3 impulse, Vec3 world_position) noexcept;
    void apply_torque_impulse(Vec3 impulse) noexcept;
    void apply_central_force(Vec3 force) noexcept;
    void apply_force(Vec3 force, Vec3 world_position) noexcept;
    void apply_torque(Vec3 torque) noexcept;
    void set_constant_force(Vec3 force) noexcept;
    [[nodiscard]] Vec3 constant_force() const noexcept {
        return constant_force_;
    }
    void set_constant_torque(Vec3 torque) noexcept;
    [[nodiscard]] Vec3 constant_torque() const noexcept {
        return constant_torque_;
    }

    [[nodiscard]] std::uint32_t island() const noexcept {
        return island_;
    }
    [[nodiscard]] float sleep_velocity() const noexcept {
        return sleep_velocity_;
    }

    void set_simulated(bool simulated) noexcept;
    [[nodiscard]] bool simulated() const noexcept {
        return simulated_;
    }

    void set_bullet(bool bullet) noexcept {
        bullet_ = bullet;
    }
    [[nodiscard]] bool bullet() const noexcept {
        return bullet_;
    }

    void set_can_sleep(bool can_sleep) noexcept;
    [[nodiscard]] bool can_sleep() const noexcept {
        return can_sleep_;
    }
    void set_sleeping(bool sleeping) noexcept;
    [[nodiscard]] bool sleeping() const noexcept {
        return sleeping_;
    }

    void set_voxel_grid(VoxelGridHandle grid) noexcept {
        voxel_grid_ = grid;
    }
    [[nodiscard]] VoxelGridHandle voxel_grid() const noexcept {
        return voxel_grid_;
    }

  private:
    friend struct PhysicsWorldAccess;

    void wake() noexcept;
    void notify() noexcept;

    std::vector<BoxShape> shapes_;
    Transform transform_{};
    Quat rotation_{};
    Vec3 linear_velocity_{};
    Vec3 angular_velocity_{};
    Vec3 applied_force_{};
    Vec3 applied_torque_{};
    Vec3 constant_force_{};
    Vec3 constant_torque_{};
    float mass_override_{};
    float mass_{1.0F};
    float inverse_mass_{1.0F};
    Vec3 center_of_mass_{};
    Basis inertia_{};
    Basis inverse_inertia_local_{};
    Basis inverse_inertia_world_{};
    float min_extent_{};
    Vec3 max_extent_{};
    float gravity_scale_{1.0F};
    float linear_damp_{};
    float angular_damp_{};
    bool collidable_{};
    bool simulated_{true};
    bool can_sleep_{true};
    bool bullet_{};
    bool sleeping_{};
    float sleep_time_{};
    float sleep_velocity_{};
    std::uint32_t island_{};
    std::uint32_t shape_generation_{1};
    std::uint32_t mass_generation_{};
    VoxelGridHandle voxel_grid_{};
    std::vector<std::uint32_t>* change_log_{};
    std::uint32_t slot_{};
    bool logged_{};
};

} // namespace voxel
