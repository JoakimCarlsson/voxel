#include "renderer/render_frame_bridge.hpp"

#include <algorithm>
#include <cstdint>
#include <iterator>
#include <span>

namespace voxel {

namespace {

/** @brief Returns one when the flag is set and zero otherwise. */
[[nodiscard]] constexpr std::uint32_t flag(bool value) noexcept {
    return value ? 1U : 0U;
}

/** @brief Returns the discriminant of an enumeration as a 32-bit integer. */
template <class Enum>
[[nodiscard]] constexpr std::uint32_t discriminant(Enum value) noexcept {
    return static_cast<std::uint32_t>(value);
}

/** @brief Converts a camera. */
[[nodiscard]] RenderBridgeCamera bridge_camera(const RenderCamera& camera) {
    return RenderBridgeCamera{camera.position,
                              camera.right,
                              camera.up,
                              camera.forward,
                              camera.near_half_extents,
                              camera.z_near,
                              camera.view_projection,
                              flag(camera.orthographic)};
}

/** @brief Converts a light, folding its flags into bits. */
[[nodiscard]] RenderBridgeLight bridge_light(const RenderLight& light) {
    const std::uint32_t flags =
        (light.shadow ? render_light_flag_shadow : 0U) |
        (light.casts_cloud_shadow ? render_light_flag_casts_cloud_shadow : 0U) |
        (light.cloud_shadow ? render_light_flag_cloud_shadow : 0U) |
        (light.lights_scene ? render_light_flag_lights_scene : 0U) |
        (light.in_sky ? render_light_flag_in_sky : 0U);
    return RenderBridgeLight{discriminant(light.kind),
                             light.position,
                             light.direction,
                             light.color,
                             light.energy,
                             light.range,
                             light.spot_angle_degrees,
                             light.spot_angle_blend,
                             light.source_radius,
                             light.transmittance,
                             flags};
}

/** @brief Converts the fog settings. */
[[nodiscard]] RenderBridgeFog bridge_fog(const Fog& fog) {
    return RenderBridgeFog{flag(fog.enabled), fog.color,   fog.density,
                           fog.height,        fog.falloff, fog.anisotropy,
                           fog.distance,      fog.ambient};
}

/** @brief Converts the cloud settings. */
[[nodiscard]] RenderBridgeClouds bridge_clouds(const Clouds& clouds) {
    return RenderBridgeClouds{flag(clouds.enabled),   clouds.coverage,
                              clouds.density,         clouds.type,
                              clouds.bottom,          clouds.thickness,
                              clouds.erosion,         clouds.wind,
                              clouds.shadow,          clouds.shape_scale,
                              clouds.detail_scale,    clouds.weather_scale,
                              clouds.extinction,      clouds.forward_scattering,
                              clouds.back_scattering, clouds.back_weight,
                              clouds.sun_scale,       clouds.ambient_scale,
                              clouds.ambient_dimming, clouds.shadow_extent};
}

/** @brief Converts the environment; the weather map is left for the caller.
 */
[[nodiscard]] RenderBridgeEnvironment
bridge_environment(const RenderEnvironment& environment) {
    RenderBridgeEnvironment out{};
    out.background_mode = discriminant(environment.background_mode);
    out.background = environment.background;
    out.ambient = environment.ambient;
    out.ambient_energy = environment.ambient_energy;
    out.ambient_source = discriminant(environment.ambient_source);
    out.sky_model = discriminant(environment.sky_model);
    out.sky_top = environment.sky_top;
    out.sky_horizon = environment.sky_horizon;
    out.sky_ground = environment.sky_ground;
    out.sky_energy = environment.sky_energy;
    out.sky_haze = environment.sky_haze;
    out.star_energy = environment.star_energy;
    out.star_axis = environment.star_axis;
    out.star_rotation = environment.star_rotation;
    out.ao_enabled = flag(environment.ao_enabled);
    out.ao_distance = environment.ao_distance;
    out.ao_intensity = environment.ao_intensity;
    out.soft_shadows_enabled = flag(environment.soft_shadows_enabled);
    out.shadow_softness = environment.shadow_softness;
    out.taa_enabled = flag(environment.taa_enabled);
    out.taa_history_weight = environment.taa_history_weight;
    out.bloom_enabled = flag(environment.bloom_enabled);
    out.bloom_threshold = environment.bloom_threshold;
    out.bloom_intensity = environment.bloom_intensity;
    out.exposure = environment.exposure;
    out.exposure_mode = discriminant(environment.exposure_mode);
    out.auto_exposure = environment.auto_exposure;
    out.tonemapper = discriminant(environment.tonemapper);
    out.fog = bridge_fog(environment.fog);
    out.clouds = bridge_clouds(environment.clouds);
    out.atmosphere = environment.atmosphere;
    return out;
}

/** @brief Converts the weather. */
[[nodiscard]] RenderBridgeWeather bridge_weather(const Weather& weather) {
    const SurfaceWeather& surface = weather.surface();
    const Lightning& lightning = weather.lightning();
    return RenderBridgeWeather{
        weather.wind(),  surface.wetness,         surface.puddles,
        surface.snow,    surface.covered_wetness, surface.snow_color,
        lightning.flash, lightning.color,         weather.cover_extent()};
}

/** @brief Describes a grid by pointers into its own storage. */
[[nodiscard]] RenderBridgeGrid bridge_grid(const RenderGrid& render) {
    const VoxelGrid& grid = *render.grid;
    const std::span<const MaterialId> materials = grid.materials();
    const std::span<const Material> palette = grid.palette();
    return RenderBridgeGrid{render.handle.index, render.handle.generation,
                            grid.dims(),         grid.transform(),
                            materials.data(),    materials.size(),
                            palette.data(),      palette.size(),
                            grid.version(),      grid.transform_version()};
}

/** @brief Converts a particle style, folding its flags into bits. */
[[nodiscard]] RenderBridgeParticleStyle
bridge_style(const RenderParticleStyle& style) {
    const std::uint32_t flags =
        (style.self_shadow ? render_style_flag_self_shadow : 0U) |
        (style.receive_shadows ? render_style_flag_receive_shadows : 0U) |
        (style.cast_shadows ? render_style_flag_cast_shadows : 0U);
    return RenderBridgeParticleStyle{discriminant(style.sprite),
                                     discriminant(style.billboard),
                                     discriminant(style.shading),
                                     discriminant(style.blend),
                                     discriminant(style.layer),
                                     style.size,
                                     style.energy,
                                     style.emission,
                                     style.velocity_stretch,
                                     style.soft_distance,
                                     style.density,
                                     style.ambient_share,
                                     style.scatter_anisotropy,
                                     style.scatter_floor,
                                     flags};
}

/** @brief Converts the authored field settings. */
[[nodiscard]] RenderBridgeFieldSettings
bridge_field_settings(const ParticleField& field) {
    return RenderBridgeFieldSettings{flag(field.enabled),
                                     field.extents,
                                     field.density,
                                     field.velocity,
                                     field.speed_random,
                                     field.size_random,
                                     field.sway,
                                     field.sway_frequency,
                                     field.twinkle,
                                     field.twinkle_rate,
                                     field.alpha,
                                     field.edge_fade,
                                     field.near_fade_start,
                                     field.near_fade_end,
                                     field.minimum_pixels,
                                     discriminant(field.cover),
                                     field.impact_ratio};
}

/** @brief Converts an impact burst. */
[[nodiscard]] RenderBridgeParticleImpact
bridge_impact(const RenderParticleImpact& impact) {
    RenderBridgeParticleImpact out{};
    out.count = impact.count;
    out.style = bridge_style(impact.style);
    out.lifetime = impact.lifetime;
    out.size = impact.size;
    out.scale_minimum = impact.scale_minimum;
    out.scale_maximum = impact.scale_maximum;
    std::ranges::copy(impact.color, out.color);
    std::ranges::copy(impact.alpha, out.alpha);
    std::ranges::copy(impact.scale, out.scale);
    return out;
}

/** @brief Converts a particle field. */
[[nodiscard]] RenderBridgeParticleField
bridge_field(const RenderParticleField& field) {
    RenderBridgeParticleField out{};
    out.field = bridge_field_settings(field.field);
    out.style = bridge_style(field.style);
    out.center = field.center;
    out.wind = field.wind;
    out.color = field.color;
    out.seed = field.seed;
    out.count = field.count;
    out.state = field.state;
    std::ranges::copy(field.palette, out.palette);
    std::ranges::copy(field.palette_alpha, out.palette_alpha);
    out.impact = bridge_impact(field.impact);
    return out;
}

} // namespace

const RenderBridgeFrame& RenderFrameWire::fill(const RenderFrame& frame) {
    lights_.clear();
    std::ranges::transform(frame.lights, std::back_inserter(lights_),
                           bridge_light);
    grids_.clear();
    std::ranges::transform(frame.grids, std::back_inserter(grids_),
                           bridge_grid);
    styles_.clear();
    std::ranges::transform(frame.particle_styles, std::back_inserter(styles_),
                           bridge_style);
    fields_.clear();
    std::ranges::transform(frame.particle_fields, std::back_inserter(fields_),
                           bridge_field);

    frame_ = RenderBridgeFrame{};
    if (frame.camera) {
        frame_.has_camera = 1U;
        frame_.camera = bridge_camera(*frame.camera);
    }
    frame_.world_volume = RenderBridgeWorldVolume{
        flag(frame.world_volume.enabled), frame.world_volume.origin,
        frame.world_volume.dims};
    frame_.environment = bridge_environment(frame.environment);
    weather_map_ = frame.environment.cloud_weather_map;
    if (weather_map_ != nullptr) {
        frame_.environment.weather_map_width = weather_map_->width;
        frame_.environment.weather_map_height = weather_map_->height;
        frame_.environment.weather_map_pixels = weather_map_->pixels.data();
        frame_.environment.weather_map_byte_count = weather_map_->pixels.size();
        frame_.environment.weather_map_key = static_cast<std::uint64_t>(
            reinterpret_cast<std::uintptr_t>(weather_map_.get()));
    }
    frame_.weather = bridge_weather(frame.weather);
    frame_.lights = lights_.data();
    frame_.light_count = lights_.size();
    frame_.grids = grids_.data();
    frame_.grid_count = grids_.size();
    frame_.particle_styles = styles_.data();
    frame_.particle_style_count = styles_.size();
    frame_.particles = frame.particles.data();
    frame_.particle_count = frame.particles.size();
    frame_.particle_fields = fields_.data();
    frame_.particle_field_count = fields_.size();
    frame_.extent_width = frame.extent.width;
    frame_.extent_height = frame.extent.height;
    frame_.delta_seconds = frame.delta_seconds;
    return frame_;
}

} // namespace voxel
