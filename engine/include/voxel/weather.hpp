#pragma once

#include <algorithm>
#include <cstdint>
#include <voxel/math.hpp>

namespace voxel {

/** @brief Wetness, puddles and snow applied to world surfaces. */
struct SurfaceWeather {
    float wetness{};
    float puddles{};
    float snow{};
    float covered_wetness{0.15F};
    Color snow_color{0.92F, 0.94F, 0.98F};

    /** @brief Compares every field. */
    [[nodiscard]] bool
    operator==(const SurfaceWeather&) const noexcept = default;
};

/** @brief A lightning flash intensity and tint. */
struct Lightning {
    float flash{};
    Color color{0.75F, 0.82F, 1.0F};

    /** @brief Compares every field. */
    [[nodiscard]] bool operator==(const Lightning&) const noexcept = default;
};

/** @brief Scene-wide weather state with clamped setters. */
class Weather final {
  public:
    static constexpr float max_wind_speed = 200.0F;
    static constexpr float min_cover_extent = 16.0F;
    static constexpr float max_cover_extent = 512.0F;

    /**
     * @brief Sets the wind velocity, scaling it down to the maximum wind speed.
     */
    void set_wind(Vec3 velocity) noexcept {
        const float speed = length(velocity);
        wind_ = speed > max_wind_speed ? velocity * (max_wind_speed / speed)
                                       : velocity;
    }
    /** @brief Returns the wind velocity. */
    [[nodiscard]] Vec3 wind() const noexcept {
        return wind_;
    }

    /**
     * @brief Sets the surface weather, clamping wetness, puddles, snow and
     * covered wetness to [0, 1].
     */
    void set_surface(const SurfaceWeather& surface) noexcept {
        surface_ = surface;
        surface_.wetness = std::clamp(surface.wetness, 0.0F, 1.0F);
        surface_.puddles = std::clamp(surface.puddles, 0.0F, 1.0F);
        surface_.snow = std::clamp(surface.snow, 0.0F, 1.0F);
        surface_.covered_wetness =
            std::clamp(surface.covered_wetness, 0.0F, 1.0F);
    }
    /** @brief Returns the surface weather. */
    [[nodiscard]] const SurfaceWeather& surface() const noexcept {
        return surface_;
    }

    /** @brief Sets the lightning, clamping the flash to be non-negative. */
    void set_lightning(const Lightning& lightning) noexcept {
        lightning_ = lightning;
        lightning_.flash = std::max(lightning.flash, 0.0F);
    }
    /** @brief Returns the lightning. */
    [[nodiscard]] const Lightning& lightning() const noexcept {
        return lightning_;
    }

    /**
     * @brief Sets the cover map extent in meters, clamped to the allowed range.
     */
    void set_cover_extent(float meters) noexcept {
        cover_extent_ = std::clamp(meters, min_cover_extent, max_cover_extent);
    }
    /** @brief Returns the cover map extent in meters. */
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
