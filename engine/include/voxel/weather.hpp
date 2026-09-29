#pragma once

#include <algorithm>
#include <cstdint>
#include <voxel/math.hpp>

namespace voxel {

struct SurfaceWeather {
    float wetness{};
    float puddles{};
    float snow{};
    float covered_wetness{0.15F};
    Color snow_color{0.92F, 0.94F, 0.98F};

    [[nodiscard]] bool
    operator==(const SurfaceWeather&) const noexcept = default;
};

struct Lightning {
    float flash{};
    Color color{0.75F, 0.82F, 1.0F};

    [[nodiscard]] bool operator==(const Lightning&) const noexcept = default;
};

class Weather final {
  public:
    static constexpr float max_wind_speed = 200.0F;
    static constexpr float min_cover_extent = 16.0F;
    static constexpr float max_cover_extent = 512.0F;

    void set_wind(Vec3 velocity) noexcept {
        const float speed = length(velocity);
        wind_ = speed > max_wind_speed ? velocity * (max_wind_speed / speed)
                                       : velocity;
    }
    [[nodiscard]] Vec3 wind() const noexcept {
        return wind_;
    }

    void set_surface(const SurfaceWeather& surface) noexcept {
        surface_ = surface;
        surface_.wetness = std::clamp(surface.wetness, 0.0F, 1.0F);
        surface_.puddles = std::clamp(surface.puddles, 0.0F, 1.0F);
        surface_.snow = std::clamp(surface.snow, 0.0F, 1.0F);
        surface_.covered_wetness =
            std::clamp(surface.covered_wetness, 0.0F, 1.0F);
    }
    [[nodiscard]] const SurfaceWeather& surface() const noexcept {
        return surface_;
    }

    void set_lightning(const Lightning& lightning) noexcept {
        lightning_ = lightning;
        lightning_.flash = std::max(lightning.flash, 0.0F);
    }
    [[nodiscard]] const Lightning& lightning() const noexcept {
        return lightning_;
    }

    void set_cover_extent(float meters) noexcept {
        cover_extent_ = std::clamp(meters, min_cover_extent, max_cover_extent);
    }
    [[nodiscard]] float cover_extent() const noexcept {
        return cover_extent_;
    }

  private:
    Vec3 wind_{};
    SurfaceWeather surface_{};
    Lightning lightning_{};
    float cover_extent_{96.0F};
};

} // namespace voxel
