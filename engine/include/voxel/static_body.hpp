#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/box_shape.hpp>
#include <voxel/math.hpp>

namespace voxel {

class StaticBody final {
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

    void set_simulated(bool simulated) noexcept;
    [[nodiscard]] bool simulated() const noexcept {
        return simulated_;
    }

  private:
    friend struct PhysicsWorldAccess;

    std::vector<BoxShape> shapes_;
    Transform transform_{};
    Quat rotation_{};
    std::uint32_t shape_generation_{1};
    bool simulated_{true};
};

} // namespace voxel
