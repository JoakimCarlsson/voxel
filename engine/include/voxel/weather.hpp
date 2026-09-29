#pragma once

#include <algorithm>
#include <cstdint>
#include <voxel/math.hpp>

namespace voxel {

enum class PrecipitationKind : std::uint8_t { Rain, Snow };

struct Precipitation {
    PrecipitationKind kind{PrecipitationKind::Rain};
    float intensity{};
    float fall_speed{9.0F};
    float size{0.008F};
    float streak{0.035F};
    float radius{20.0F};
    float height{32.0F};
    float brightness{1.0F};
    float wind_drift{0.6F};
    Color color{0.75F, 0.8F, 0.9F};

    [[nodiscard]] bool
    operator==(const Precipitation&) const noexcept = default;

    [[nodiscard]] static constexpr Precipitation
    rain(float intensity) noexcept {
        Precipitation result{};
        result.intensity = intensity;
        return result;
    }

    [[nodiscard]] static constexpr Precipitation
    snow(float intensity) noexcept {
        Precipitation result{};
        result.kind = PrecipitationKind::Snow;
        result.intensity = intensity;
        result.fall_speed = 1.4F;
        result.size = 0.022F;
        result.streak = 0.0F;
        result.radius = 20.0F;
        result.height = 24.0F;
        result.brightness = 1.0F;
        result.wind_drift = 1.0F;
        result.color = Color{0.95F, 0.97F, 1.0F};
        return result;
    }
};

struct SurfaceWeather {
    float wetness{};
    float puddles{};
    float snow{};
    float sheltered_wetness{0.15F};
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
    static constexpr float min_shelter_extent = 16.0F;
    static constexpr float max_shelter_extent = 512.0F;

    void set_wind(Vec3 velocity) noexcept {
        const float speed = length(velocity);
        wind_ = speed > max_wind_speed ? velocity * (max_wind_speed / speed)
                                       : velocity;
    }
    [[nodiscard]] Vec3 wind() const noexcept {
        return wind_;
    }

    void set_precipitation(const Precipitation& precipitation) noexcept {
        precipitation_ = precipitation;
        precipitation_.intensity =
            std::clamp(precipitation.intensity, 0.0F, 1.0F);
        precipitation_.fall_speed =
            std::clamp(precipitation.fall_speed, 0.1F, 60.0F);
        precipitation_.size = std::clamp(precipitation.size, 0.001F, 0.5F);
        precipitation_.streak = std::clamp(precipitation.streak, 0.0F, 0.5F);
        precipitation_.radius = std::clamp(precipitation.radius, 4.0F, 96.0F);
        precipitation_.height = std::clamp(precipitation.height, 4.0F, 96.0F);
        precipitation_.brightness = std::max(precipitation.brightness, 0.0F);
        precipitation_.wind_drift =
            std::clamp(precipitation.wind_drift, 0.0F, 1.0F);
    }
    [[nodiscard]] const Precipitation& precipitation() const noexcept {
        return precipitation_;
    }

    void set_surface(const SurfaceWeather& surface) noexcept {
        surface_ = surface;
        surface_.wetness = std::clamp(surface.wetness, 0.0F, 1.0F);
        surface_.puddles = std::clamp(surface.puddles, 0.0F, 1.0F);
        surface_.snow = std::clamp(surface.snow, 0.0F, 1.0F);
        surface_.sheltered_wetness =
            std::clamp(surface.sheltered_wetness, 0.0F, 1.0F);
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

    void set_shelter_extent(float meters) noexcept {
        shelter_extent_ =
            std::clamp(meters, min_shelter_extent, max_shelter_extent);
    }
    [[nodiscard]] float shelter_extent() const noexcept {
        return shelter_extent_;
    }

  private:
    Vec3 wind_{};
    Precipitation precipitation_{};
    SurfaceWeather surface_{};
    Lightning lightning_{};
    float shelter_extent_{96.0F};
};

} // namespace voxel
