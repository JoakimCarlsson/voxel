#pragma once

#include <voxel/math.hpp>

namespace voxel {

class Environment final {
  public:
    void set_background_color(Color color) noexcept {
        background_ = color;
    }
    [[nodiscard]] Color background_color() const noexcept {
        return background_;
    }

    void set_ambient_color(Color color) noexcept {
        ambient_ = color;
    }
    [[nodiscard]] Color ambient_color() const noexcept {
        return ambient_;
    }

    void set_ambient_energy(float energy) noexcept {
        ambient_energy_ = energy;
    }
    [[nodiscard]] float ambient_energy() const noexcept {
        return ambient_energy_;
    }

  private:
    Color background_{0.018F, 0.024F, 0.035F};
    Color ambient_{0.35F, 0.38F, 0.45F};
    float ambient_energy_{1.0F};
};

} // namespace voxel
