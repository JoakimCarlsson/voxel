#pragma once

#include <voxel/math.hpp>

namespace voxel {

class DirectionalLight final {
  public:
    void set_enabled(bool enabled) noexcept {
        enabled_ = enabled;
    }
    [[nodiscard]] bool enabled() const noexcept {
        return enabled_;
    }

    void set_direction(Vec3 world_direction) noexcept {
        direction_ = normalize(world_direction);
    }
    [[nodiscard]] Vec3 direction() const noexcept {
        return direction_;
    }

    void set_color(Color color) noexcept {
        color_ = color;
    }
    [[nodiscard]] Color color() const noexcept {
        return color_;
    }

    void set_energy(float energy) noexcept {
        energy_ = energy;
    }
    [[nodiscard]] float energy() const noexcept {
        return energy_;
    }

  private:
    bool enabled_{true};
    Vec3 direction_{normalize(Vec3{-0.4F, -1.0F, -0.6F})};
    Color color_{};
    float energy_{1.0F};
};

} // namespace voxel
