#pragma once

#include <algorithm>
#include <cstdint>
#include <memory>
#include <voxel/image.hpp>
#include <voxel/math.hpp>

namespace voxel {

enum class BackgroundMode : std::uint8_t { Color, Sky };
enum class AmbientSource : std::uint8_t { Color, Sky };
enum class Tonemapper : std::uint8_t { Linear, Aces };
enum class SkyModel : std::uint8_t { Gradient, Physical };
enum class ExposureMode : std::uint8_t { Manual, Auto };

struct Fog {
    bool enabled{};
    Color color{0.82F, 0.86F, 0.92F};
    float density{0.03F};
    float height{0.0F};
    float falloff{0.2F};
    float anisotropy{0.6F};
    float distance{60.0F};
    float ambient{1.0F};

    [[nodiscard]] bool operator==(const Fog&) const noexcept = default;
};

struct Atmosphere {
    float planet_radius{6360000.0F};
    float height{100000.0F};
    Color rayleigh{1.0F, 1.0F, 1.0F};
    float rayleigh_height{8000.0F};
    float mie_height{1200.0F};
    float mie_anisotropy{0.8F};
    float ozone{1.0F};

    [[nodiscard]] bool operator==(const Atmosphere&) const noexcept = default;
};

struct Clouds {
    bool enabled{};
    float coverage{0.45F};
    float density{1.0F};
    float type{0.75F};
    float bottom{1500.0F};
    float thickness{2500.0F};
    float erosion{1.0F};
    Vec3 wind{36.0F, 1.5F, 12.0F};
    float shadow{1.0F};
    float shape_scale{6000.0F};
    float detail_scale{1500.0F};
    float weather_scale{40000.0F};
    float extinction{0.06F};
    float forward_scattering{0.7F};
    float back_scattering{-0.25F};
    float back_weight{0.3F};
    float sun_scale{2.0F};
    float ambient_scale{0.7F};
    float ambient_dimming{0.4F};
    float shadow_extent{4096.0F};

    [[nodiscard]] bool operator==(const Clouds&) const noexcept = default;
};

struct AutoExposure {
    float minimum{0.125F};
    float maximum{16.0F};
    float speed{2.0F};
    float key{0.18F};

    [[nodiscard]] bool operator==(const AutoExposure&) const noexcept = default;
};

class Environment final {
  public:
    void set_background_mode(BackgroundMode mode) noexcept {
        background_mode_ = mode;
    }
    [[nodiscard]] BackgroundMode background_mode() const noexcept {
        return background_mode_;
    }

    void set_background_color(Color color) noexcept {
        background_ = color;
    }
    [[nodiscard]] Color background_color() const noexcept {
        return background_;
    }

    void set_sky_model(SkyModel model) noexcept {
        sky_model_ = model;
    }
    [[nodiscard]] SkyModel sky_model() const noexcept {
        return sky_model_;
    }

    void set_sky_top_color(Color color) noexcept {
        sky_top_ = color;
    }
    [[nodiscard]] Color sky_top_color() const noexcept {
        return sky_top_;
    }
    void set_sky_horizon_color(Color color) noexcept {
        sky_horizon_ = color;
    }
    [[nodiscard]] Color sky_horizon_color() const noexcept {
        return sky_horizon_;
    }
    void set_sky_ground_color(Color color) noexcept {
        sky_ground_ = color;
    }
    [[nodiscard]] Color sky_ground_color() const noexcept {
        return sky_ground_;
    }
    void set_sky_energy(float energy) noexcept {
        sky_energy_ = std::max(energy, 0.0F);
    }
    [[nodiscard]] float sky_energy() const noexcept {
        return sky_energy_;
    }
    void set_sky_haze(float haze) noexcept {
        sky_haze_ = std::clamp(haze, 0.0F, max_sky_haze);
    }
    [[nodiscard]] float sky_haze() const noexcept {
        return sky_haze_;
    }

    void set_star_energy(float energy) noexcept {
        star_energy_ = std::max(energy, 0.0F);
    }
    [[nodiscard]] float star_energy() const noexcept {
        return star_energy_;
    }
    void set_star_axis(Vec3 axis) noexcept {
        const float size = length(axis);
        star_axis_ = size > 1e-6F ? axis / size : Vec3{1.0F, 0.0F, 0.0F};
    }
    [[nodiscard]] Vec3 star_axis() const noexcept {
        return star_axis_;
    }
    void set_star_rotation(float degrees) noexcept {
        star_rotation_ = degrees;
    }
    [[nodiscard]] float star_rotation() const noexcept {
        return star_rotation_;
    }

    void set_ambient_source(AmbientSource source) noexcept {
        ambient_source_ = source;
    }
    [[nodiscard]] AmbientSource ambient_source() const noexcept {
        return ambient_source_;
    }
    void set_ambient_color(Color color) noexcept {
        ambient_ = color;
    }
    [[nodiscard]] Color ambient_color() const noexcept {
        return ambient_;
    }
    void set_ambient_energy(float energy) noexcept {
        ambient_energy_ = std::max(energy, 0.0F);
    }
    [[nodiscard]] float ambient_energy() const noexcept {
        return ambient_energy_;
    }

    void set_ambient_occlusion_enabled(bool enabled) noexcept {
        ao_enabled_ = enabled;
    }
    [[nodiscard]] bool ambient_occlusion_enabled() const noexcept {
        return ao_enabled_;
    }
    void set_ambient_occlusion_distance(float meters) noexcept {
        ao_distance_ = std::clamp(meters, min_ao_distance, max_ao_distance);
    }
    [[nodiscard]] float ambient_occlusion_distance() const noexcept {
        return ao_distance_;
    }
    void set_ambient_occlusion_intensity(float intensity) noexcept {
        ao_intensity_ = std::clamp(intensity, 0.0F, 1.0F);
    }
    [[nodiscard]] float ambient_occlusion_intensity() const noexcept {
        return ao_intensity_;
    }

    void set_soft_shadows_enabled(bool enabled) noexcept {
        soft_shadows_enabled_ = enabled;
    }
    [[nodiscard]] bool soft_shadows_enabled() const noexcept {
        return soft_shadows_enabled_;
    }
    void set_shadow_softness(float softness) noexcept {
        shadow_softness_ = std::clamp(softness, 0.0F, 4.0F);
    }
    [[nodiscard]] float shadow_softness() const noexcept {
        return shadow_softness_;
    }

    void set_taa_enabled(bool enabled) noexcept {
        taa_enabled_ = enabled;
    }
    [[nodiscard]] bool taa_enabled() const noexcept {
        return taa_enabled_;
    }
    void set_taa_history_weight(float weight) noexcept {
        taa_history_weight_ = std::clamp(weight, 0.0F, 0.95F);
    }
    [[nodiscard]] float taa_history_weight() const noexcept {
        return taa_history_weight_;
    }

    void set_bloom_enabled(bool enabled) noexcept {
        bloom_enabled_ = enabled;
    }
    [[nodiscard]] bool bloom_enabled() const noexcept {
        return bloom_enabled_;
    }
    void set_bloom_threshold(float threshold) noexcept {
        bloom_threshold_ = std::max(threshold, 0.0F);
    }
    [[nodiscard]] float bloom_threshold() const noexcept {
        return bloom_threshold_;
    }
    void set_bloom_intensity(float intensity) noexcept {
        bloom_intensity_ = std::clamp(intensity, 0.0F, 1.0F);
    }
    [[nodiscard]] float bloom_intensity() const noexcept {
        return bloom_intensity_;
    }

    void set_exposure(float exposure) noexcept {
        exposure_ = std::max(exposure, min_exposure);
    }
    [[nodiscard]] float exposure() const noexcept {
        return exposure_;
    }

    void set_exposure_mode(ExposureMode mode) noexcept {
        exposure_mode_ = mode;
    }
    [[nodiscard]] ExposureMode exposure_mode() const noexcept {
        return exposure_mode_;
    }
    void set_auto_exposure(const AutoExposure& settings) noexcept {
        auto_exposure_.minimum = std::max(settings.minimum, min_exposure);
        auto_exposure_.maximum =
            std::max(settings.maximum, auto_exposure_.minimum);
        auto_exposure_.speed = std::max(settings.speed, 0.0F);
        auto_exposure_.key = std::max(settings.key, min_exposure);
    }
    [[nodiscard]] const AutoExposure& auto_exposure() const noexcept {
        return auto_exposure_;
    }

    void set_tonemapper(Tonemapper tonemapper) noexcept {
        tonemapper_ = tonemapper;
    }
    [[nodiscard]] Tonemapper tonemapper() const noexcept {
        return tonemapper_;
    }

    void set_fog(const Fog& fog) noexcept {
        fog_ = fog;
        fog_.density = std::max(fog.density, 0.0F);
        fog_.falloff = std::max(fog.falloff, 0.0F);
        fog_.anisotropy = std::clamp(fog.anisotropy, -0.95F, 0.95F);
        fog_.distance = std::clamp(fog.distance, 1.0F, max_fog_distance);
        fog_.ambient = std::max(fog.ambient, 0.0F);
    }
    [[nodiscard]] const Fog& fog() const noexcept {
        return fog_;
    }

    void set_clouds(const Clouds& clouds) noexcept {
        clouds_ = clouds;
        clouds_.coverage = std::clamp(clouds.coverage, 0.0F, 1.0F);
        clouds_.density = std::clamp(clouds.density, 0.0F, max_cloud_density);
        clouds_.type = std::clamp(clouds.type, 0.0F, 1.0F);
        clouds_.bottom = std::clamp(clouds.bottom, 0.0F, max_cloud_altitude);
        clouds_.thickness = std::clamp(clouds.thickness, min_cloud_thickness,
                                       max_cloud_thickness);
        clouds_.erosion = std::clamp(clouds.erosion, 0.0F, 1.0F);
        clouds_.shadow = std::clamp(clouds.shadow, 0.0F, 1.0F);
        clouds_.shape_scale = std::max(clouds.shape_scale, min_cloud_scale);
        clouds_.detail_scale = std::max(clouds.detail_scale, min_cloud_scale);
        clouds_.weather_scale = std::max(clouds.weather_scale, min_cloud_scale);
        clouds_.extinction = std::max(clouds.extinction, 0.0F);
        clouds_.forward_scattering =
            std::clamp(clouds.forward_scattering, -0.95F, 0.95F);
        clouds_.back_scattering =
            std::clamp(clouds.back_scattering, -0.95F, 0.95F);
        clouds_.back_weight = std::clamp(clouds.back_weight, 0.0F, 1.0F);
        clouds_.sun_scale = std::max(clouds.sun_scale, 0.0F);
        clouds_.ambient_scale = std::max(clouds.ambient_scale, 0.0F);
        clouds_.ambient_dimming =
            std::clamp(clouds.ambient_dimming, 0.0F, 1.0F);
        clouds_.shadow_extent = std::clamp(
            clouds.shadow_extent, min_cloud_scale, max_cloud_shadow_extent);
    }
    [[nodiscard]] const Clouds& clouds() const noexcept {
        return clouds_;
    }

    void set_cloud_weather_map(std::shared_ptr<const Image> map) noexcept {
        cloud_weather_map_ = std::move(map);
    }
    [[nodiscard]] const std::shared_ptr<const Image>&
    cloud_weather_map() const noexcept {
        return cloud_weather_map_;
    }

    void set_atmosphere(const Atmosphere& atmosphere) noexcept {
        atmosphere_.planet_radius = std::clamp(
            atmosphere.planet_radius, min_planet_radius, max_planet_radius);
        atmosphere_.height = std::clamp(
            atmosphere.height, min_atmosphere_height, max_atmosphere_height);
        atmosphere_.rayleigh = Color{std::max(atmosphere.rayleigh.r, 0.0F),
                                     std::max(atmosphere.rayleigh.g, 0.0F),
                                     std::max(atmosphere.rayleigh.b, 0.0F)};
        atmosphere_.rayleigh_height =
            std::max(atmosphere.rayleigh_height, min_scale_height);
        atmosphere_.mie_height =
            std::max(atmosphere.mie_height, min_scale_height);
        atmosphere_.mie_anisotropy =
            std::clamp(atmosphere.mie_anisotropy, -0.95F, 0.95F);
        atmosphere_.ozone = std::max(atmosphere.ozone, 0.0F);
    }
    [[nodiscard]] const Atmosphere& atmosphere() const noexcept {
        return atmosphere_;
    }

  private:
    static constexpr float max_fog_distance = 500.0F;
    static constexpr float min_ao_distance = 0.1F;
    static constexpr float max_ao_distance = 50.0F;
    static constexpr float min_exposure = 1e-4F;
    static constexpr float max_sky_haze = 10.0F;
    static constexpr float max_cloud_density = 10.0F;
    static constexpr float max_cloud_altitude = 20000.0F;
    static constexpr float min_cloud_thickness = 100.0F;
    static constexpr float max_cloud_thickness = 10000.0F;
    static constexpr float min_cloud_scale = 10.0F;
    static constexpr float max_cloud_shadow_extent = 100000.0F;
    static constexpr float min_planet_radius = 1000.0F;
    static constexpr float max_planet_radius = 1e8F;
    static constexpr float min_atmosphere_height = 100.0F;
    static constexpr float max_atmosphere_height = 1e6F;
    static constexpr float min_scale_height = 1.0F;

    BackgroundMode background_mode_{BackgroundMode::Sky};
    Color background_{0.018F, 0.024F, 0.035F};
    SkyModel sky_model_{SkyModel::Gradient};
    Color sky_top_{0.25F, 0.45F, 0.85F};
    Color sky_horizon_{0.65F, 0.75F, 0.90F};
    Color sky_ground_{0.20F, 0.18F, 0.16F};
    float sky_energy_{1.0F};
    float sky_haze_{1.0F};
    float star_energy_{};
    Vec3 star_axis_{1.0F, 0.0F, 0.0F};
    float star_rotation_{};
    AmbientSource ambient_source_{AmbientSource::Sky};
    Color ambient_{0.35F, 0.38F, 0.45F};
    float ambient_energy_{1.0F};
    bool ao_enabled_{true};
    float ao_distance_{2.4F};
    float ao_intensity_{1.0F};
    bool soft_shadows_enabled_{true};
    float shadow_softness_{1.0F};
    bool taa_enabled_{true};
    float taa_history_weight_{0.92F};
    bool bloom_enabled_{true};
    float bloom_threshold_{1.0F};
    float bloom_intensity_{0.08F};
    float exposure_{1.0F};
    ExposureMode exposure_mode_{ExposureMode::Manual};
    AutoExposure auto_exposure_{};
    Tonemapper tonemapper_{Tonemapper::Aces};
    Fog fog_{};
    Clouds clouds_{};
    Atmosphere atmosphere_{};
    std::shared_ptr<const Image> cloud_weather_map_;
};

} // namespace voxel
