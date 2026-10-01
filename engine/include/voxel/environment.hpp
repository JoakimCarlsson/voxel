#pragma once

#include <algorithm>
#include <cstdint>
#include <memory>
#include <voxel/image.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief What fills the screen behind the scene. */
enum class BackgroundMode : std::uint8_t { Color, Sky };
/** @brief Where ambient light comes from. */
enum class AmbientSource : std::uint8_t { Color, Sky };
/** @brief Tone mapping curve. */
enum class Tonemapper : std::uint8_t { Linear, Aces };
/** @brief Sky rendering model. */
enum class SkyModel : std::uint8_t { Gradient, Physical };
/** @brief How exposure is chosen. */
enum class ExposureMode : std::uint8_t { Manual, Auto };

/** @brief Distance and height fog settings. */
struct Fog {
    bool enabled{};
    Color color{0.82F, 0.86F, 0.92F};
    float density{0.03F};
    float height{0.0F};
    float falloff{0.2F};
    float anisotropy{0.6F};
    float distance{60.0F};
    float ambient{1.0F};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool operator==(const Fog&) const noexcept = default;
};

/** @brief Physical atmosphere scattering parameters. */
struct Atmosphere {
    float planet_radius{6360000.0F};
    float height{100000.0F};
    Color rayleigh{1.0F, 1.0F, 1.0F};
    float rayleigh_height{8000.0F};
    float mie_height{1200.0F};
    float mie_anisotropy{0.8F};
    float ozone{1.0F};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool operator==(const Atmosphere&) const noexcept = default;
};

/** @brief Volumetric cloud settings. */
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

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool operator==(const Clouds&) const noexcept = default;
};

/** @brief Limits and adaptation of automatic exposure. */
struct AutoExposure {
    float minimum{0.125F};
    float maximum{16.0F};
    float speed{2.0F};
    float key{0.18F};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool operator==(const AutoExposure&) const noexcept = default;
};

/** @brief Sky, lighting and post-processing settings of a scene. */
class Environment final {
  public:
    /**
     * @brief Sets the background mode.
     * @param mode Background mode.
     */
    void set_background_mode(BackgroundMode mode) noexcept {
        background_mode_ = mode;
    }
    /**
     * @brief Returns the background mode.
     * @return Background mode.
     */
    [[nodiscard]] BackgroundMode background_mode() const noexcept {
        return background_mode_;
    }

    /**
     * @brief Sets the background color.
     * @param color Color used with the color background mode.
     */
    void set_background_color(Color color) noexcept {
        background_ = color;
    }
    /**
     * @brief Returns the background color.
     * @return Color used with the color background mode.
     */
    [[nodiscard]] Color background_color() const noexcept {
        return background_;
    }

    /**
     * @brief Sets the sky model.
     * @param model Sky model.
     */
    void set_sky_model(SkyModel model) noexcept {
        sky_model_ = model;
    }
    /**
     * @brief Returns the sky model.
     * @return Sky model.
     */
    [[nodiscard]] SkyModel sky_model() const noexcept {
        return sky_model_;
    }

    /**
     * @brief Sets the sky top color.
     * @param color Gradient color at the zenith.
     */
    void set_sky_top_color(Color color) noexcept {
        sky_top_ = color;
    }
    /**
     * @brief Returns the sky top color.
     * @return Gradient color at the zenith.
     */
    [[nodiscard]] Color sky_top_color() const noexcept {
        return sky_top_;
    }
    /**
     * @brief Sets the sky horizon color.
     * @param color Gradient color at the horizon.
     */
    void set_sky_horizon_color(Color color) noexcept {
        sky_horizon_ = color;
    }
    /**
     * @brief Returns the sky horizon color.
     * @return Gradient color at the horizon.
     */
    [[nodiscard]] Color sky_horizon_color() const noexcept {
        return sky_horizon_;
    }
    /**
     * @brief Sets the sky ground color.
     * @param color Gradient color below the horizon.
     */
    void set_sky_ground_color(Color color) noexcept {
        sky_ground_ = color;
    }
    /**
     * @brief Returns the sky ground color.
     * @return Gradient color below the horizon.
     */
    [[nodiscard]] Color sky_ground_color() const noexcept {
        return sky_ground_;
    }
    /**
     * @brief Sets the sky energy, clamped to zero or more.
     * @param energy Brightness multiplier.
     */
    void set_sky_energy(float energy) noexcept {
        sky_energy_ = std::max(energy, 0.0F);
    }
    /**
     * @brief Returns the sky energy.
     * @return Brightness multiplier.
     */
    [[nodiscard]] float sky_energy() const noexcept {
        return sky_energy_;
    }
    /**
     * @brief Sets the sky haze, clamped to a maximum.
     * @param haze Haze amount.
     */
    void set_sky_haze(float haze) noexcept {
        sky_haze_ = std::clamp(haze, 0.0F, max_sky_haze);
    }
    /**
     * @brief Returns the sky haze.
     * @return Haze amount.
     */
    [[nodiscard]] float sky_haze() const noexcept {
        return sky_haze_;
    }

    /**
     * @brief Sets the star energy, clamped to zero or more.
     * @param energy Star brightness multiplier.
     */
    void set_star_energy(float energy) noexcept {
        star_energy_ = std::max(energy, 0.0F);
    }
    /**
     * @brief Returns the star energy.
     * @return Star brightness multiplier.
     */
    [[nodiscard]] float star_energy() const noexcept {
        return star_energy_;
    }
    /**
     * @brief Sets the star field axis, falling back to X for a zero vector.
     * @param axis Rotation axis, normalized on assignment.
     */
    void set_star_axis(Vec3 axis) noexcept {
        const float size = length(axis);
        star_axis_ = size > 1e-6F ? axis / size : Vec3{1.0F, 0.0F, 0.0F};
    }
    /**
     * @brief Returns the star field axis.
     * @return Rotation axis, normalized on assignment.
     */
    [[nodiscard]] Vec3 star_axis() const noexcept {
        return star_axis_;
    }
    /**
     * @brief Sets the star field rotation.
     * @param degrees Rotation angle in degrees.
     */
    void set_star_rotation(float degrees) noexcept {
        star_rotation_ = degrees;
    }
    /**
     * @brief Returns the star field rotation.
     * @return Rotation angle in degrees.
     */
    [[nodiscard]] float star_rotation() const noexcept {
        return star_rotation_;
    }

    /**
     * @brief Sets the ambient light source.
     * @param source Ambient source.
     */
    void set_ambient_source(AmbientSource source) noexcept {
        ambient_source_ = source;
    }
    /**
     * @brief Returns the ambient light source.
     * @return Ambient source.
     */
    [[nodiscard]] AmbientSource ambient_source() const noexcept {
        return ambient_source_;
    }
    /**
     * @brief Sets the ambient color.
     * @param color Color used with the color ambient source.
     */
    void set_ambient_color(Color color) noexcept {
        ambient_ = color;
    }
    /**
     * @brief Returns the ambient color.
     * @return Color used with the color ambient source.
     */
    [[nodiscard]] Color ambient_color() const noexcept {
        return ambient_;
    }
    /**
     * @brief Sets the ambient energy, clamped to zero or more.
     * @param energy Brightness multiplier.
     */
    void set_ambient_energy(float energy) noexcept {
        ambient_energy_ = std::max(energy, 0.0F);
    }
    /**
     * @brief Returns the ambient energy.
     * @return Brightness multiplier.
     */
    [[nodiscard]] float ambient_energy() const noexcept {
        return ambient_energy_;
    }

    /**
     * @brief Sets the ambient occlusion enabled flag.
     * @param enabled True to enable ambient occlusion.
     */
    void set_ambient_occlusion_enabled(bool enabled) noexcept {
        ao_enabled_ = enabled;
    }
    /**
     * @brief Returns the ambient occlusion enabled flag.
     * @return True to enable ambient occlusion.
     */
    [[nodiscard]] bool ambient_occlusion_enabled() const noexcept {
        return ao_enabled_;
    }
    /**
     * @brief Sets the ambient occlusion distance, clamped to the supported
     * range.
     * @param meters Distance in meters.
     */
    void set_ambient_occlusion_distance(float meters) noexcept {
        ao_distance_ = std::clamp(meters, min_ao_distance, max_ao_distance);
    }
    /**
     * @brief Returns the ambient occlusion distance.
     * @return Distance in meters.
     */
    [[nodiscard]] float ambient_occlusion_distance() const noexcept {
        return ao_distance_;
    }
    /**
     * @brief Sets the ambient occlusion intensity, clamped to 0..1.
     * @param intensity Strength from 0 to 1.
     */
    void set_ambient_occlusion_intensity(float intensity) noexcept {
        ao_intensity_ = std::clamp(intensity, 0.0F, 1.0F);
    }
    /**
     * @brief Returns the ambient occlusion intensity.
     * @return Strength from 0 to 1.
     */
    [[nodiscard]] float ambient_occlusion_intensity() const noexcept {
        return ao_intensity_;
    }

    /**
     * @brief Sets the soft shadows enabled flag.
     * @param enabled True to enable soft shadows.
     */
    void set_soft_shadows_enabled(bool enabled) noexcept {
        soft_shadows_enabled_ = enabled;
    }
    /**
     * @brief Returns the soft shadows enabled flag.
     * @return True to enable soft shadows.
     */
    [[nodiscard]] bool soft_shadows_enabled() const noexcept {
        return soft_shadows_enabled_;
    }
    /**
     * @brief Sets the shadow softness, clamped to 0..4.
     * @param softness Softness from 0 to 4.
     */
    void set_shadow_softness(float softness) noexcept {
        shadow_softness_ = std::clamp(softness, 0.0F, 4.0F);
    }
    /**
     * @brief Returns the shadow softness.
     * @return Softness from 0 to 4.
     */
    [[nodiscard]] float shadow_softness() const noexcept {
        return shadow_softness_;
    }

    /**
     * @brief Sets the temporal anti-aliasing enabled flag.
     * @param enabled True to enable temporal anti-aliasing.
     */
    void set_taa_enabled(bool enabled) noexcept {
        taa_enabled_ = enabled;
    }
    /**
     * @brief Returns the temporal anti-aliasing enabled flag.
     * @return True to enable temporal anti-aliasing.
     */
    [[nodiscard]] bool taa_enabled() const noexcept {
        return taa_enabled_;
    }
    /**
     * @brief Sets the temporal anti-aliasing history weight, clamped below
     * 0.95.
     * @param weight Weight of the history frame.
     */
    void set_taa_history_weight(float weight) noexcept {
        taa_history_weight_ = std::clamp(weight, 0.0F, 0.95F);
    }
    /**
     * @brief Returns the temporal anti-aliasing history weight.
     * @return Weight of the history frame.
     */
    [[nodiscard]] float taa_history_weight() const noexcept {
        return taa_history_weight_;
    }

    /**
     * @brief Sets the bloom enabled flag.
     * @param enabled True to enable bloom.
     */
    void set_bloom_enabled(bool enabled) noexcept {
        bloom_enabled_ = enabled;
    }
    /**
     * @brief Returns the bloom enabled flag.
     * @return True to enable bloom.
     */
    [[nodiscard]] bool bloom_enabled() const noexcept {
        return bloom_enabled_;
    }
    /**
     * @brief Sets the bloom threshold, clamped to zero or more.
     * @param threshold Brightness above which bloom starts.
     */
    void set_bloom_threshold(float threshold) noexcept {
        bloom_threshold_ = std::max(threshold, 0.0F);
    }
    /**
     * @brief Returns the bloom threshold.
     * @return Brightness above which bloom starts.
     */
    [[nodiscard]] float bloom_threshold() const noexcept {
        return bloom_threshold_;
    }
    /**
     * @brief Sets the bloom intensity, clamped to 0..1.
     * @param intensity Bloom strength from 0 to 1.
     */
    void set_bloom_intensity(float intensity) noexcept {
        bloom_intensity_ = std::clamp(intensity, 0.0F, 1.0F);
    }
    /**
     * @brief Returns the bloom intensity.
     * @return Bloom strength from 0 to 1.
     */
    [[nodiscard]] float bloom_intensity() const noexcept {
        return bloom_intensity_;
    }

    /**
     * @brief Sets the manual exposure, clamped to a small positive minimum.
     * @param exposure Exposure multiplier.
     */
    void set_exposure(float exposure) noexcept {
        exposure_ = std::max(exposure, min_exposure);
    }
    /**
     * @brief Returns the manual exposure.
     * @return Exposure multiplier.
     */
    [[nodiscard]] float exposure() const noexcept {
        return exposure_;
    }

    /**
     * @brief Sets the exposure mode.
     * @param mode Exposure mode.
     */
    void set_exposure_mode(ExposureMode mode) noexcept {
        exposure_mode_ = mode;
    }
    /**
     * @brief Returns the exposure mode.
     * @return Exposure mode.
     */
    [[nodiscard]] ExposureMode exposure_mode() const noexcept {
        return exposure_mode_;
    }
    /**
     * @brief Sets the automatic exposure limits, keeping them consistent.
     * @param settings Requested limits; the maximum is raised to at least the
     * minimum.
     */
    void set_auto_exposure(const AutoExposure& settings) noexcept {
        auto_exposure_.minimum = std::max(settings.minimum, min_exposure);
        auto_exposure_.maximum =
            std::max(settings.maximum, auto_exposure_.minimum);
        auto_exposure_.speed = std::max(settings.speed, 0.0F);
        auto_exposure_.key = std::max(settings.key, min_exposure);
    }
    /**
     * @brief Returns the automatic exposure settings.
     * @return The settings.
     */
    [[nodiscard]] const AutoExposure& auto_exposure() const noexcept {
        return auto_exposure_;
    }

    /**
     * @brief Sets the tonemapper.
     * @param tonemapper Tone mapping curve.
     */
    void set_tonemapper(Tonemapper tonemapper) noexcept {
        tonemapper_ = tonemapper;
    }
    /**
     * @brief Returns the tonemapper.
     * @return Tone mapping curve.
     */
    [[nodiscard]] Tonemapper tonemapper() const noexcept {
        return tonemapper_;
    }

    /**
     * @brief Sets the fog, clamping each member to its valid range.
     * @param fog Requested fog settings.
     */
    void set_fog(const Fog& fog) noexcept {
        fog_ = fog;
        fog_.density = std::max(fog.density, 0.0F);
        fog_.falloff = std::max(fog.falloff, 0.0F);
        fog_.anisotropy = std::clamp(fog.anisotropy, -0.95F, 0.95F);
        fog_.distance = std::clamp(fog.distance, 1.0F, max_fog_distance);
        fog_.ambient = std::max(fog.ambient, 0.0F);
    }
    /**
     * @brief Returns the fog settings.
     * @return The settings.
     */
    [[nodiscard]] const Fog& fog() const noexcept {
        return fog_;
    }

    /**
     * @brief Sets the clouds, clamping each member to its valid range.
     * @param clouds Requested cloud settings.
     */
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
    /**
     * @brief Returns the cloud settings.
     * @return The settings.
     */
    [[nodiscard]] const Clouds& clouds() const noexcept {
        return clouds_;
    }

    /**
     * @brief Sets the image that drives cloud coverage across the sky.
     * @param map Shared weather map, or null for none.
     */
    void set_cloud_weather_map(std::shared_ptr<const Image> map) noexcept {
        cloud_weather_map_ = std::move(map);
    }
    /**
     * @brief Returns the cloud weather map.
     * @return Shared weather map, null when none.
     */
    [[nodiscard]] const std::shared_ptr<const Image>&
    cloud_weather_map() const noexcept {
        return cloud_weather_map_;
    }

    /**
     * @brief Sets the atmosphere, clamping each member to its valid range.
     * @param atmosphere Requested atmosphere settings.
     */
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
    /**
     * @brief Returns the atmosphere settings.
     * @return The settings.
     */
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
