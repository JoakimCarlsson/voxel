#include "renderer/voxel_constants.hpp"

#include "renderer/atmosphere.hpp"
#include "renderer/lighting_math.hpp"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <numbers>
#include <span>

namespace voxel {

namespace {

/** @brief Returns the color's channels as a vector. */
[[nodiscard]] constexpr Vec3 to_vec3(Color color) noexcept {
    return Vec3{color.r, color.g, color.b};
}

/** @brief Returns the Halton sequence value for the index in the given base. */
[[nodiscard]] float halton(std::uint32_t index, std::uint32_t base) noexcept {
    float result = 0.0F;
    float scale = 1.0F;
    while (index > 0) {
        scale /= static_cast<float>(base);
        result += scale * static_cast<float>(index % base);
        index /= base;
    }
    return result;
}

/** @brief Returns the sub-pixel jitter in clip units for the frame, cycling
 * through eight Halton samples; zero for an empty extent. */
[[nodiscard]] Vec2 frame_jitter(std::uint32_t frame_index,
                                Extent extent) noexcept {
    if (extent.width == 0 || extent.height == 0) {
        return {};
    }
    const std::uint32_t sample = frame_index % 8U + 1U;
    return Vec2{
        (halton(sample, 2U) - 0.5F) * 2.0F / static_cast<float>(extent.width),
        (halton(sample, 3U) - 0.5F) * 2.0F / static_cast<float>(extent.height)};
}

/** @brief Returns the projection offset by the jitter in clip space. */
[[nodiscard]] Mat4 jitter_projection(Mat4 projection, Vec2 jitter) noexcept {
    for (std::size_t column = 0; column < 4; ++column) {
        projection.m[column * 4] += jitter.x * projection.m[column * 4 + 3];
        projection.m[column * 4 + 1] += jitter.y * projection.m[column * 4 + 3];
    }
    return projection;
}

/** @brief Returns the frame's jitter, or zero without a camera or with
 * anti-aliasing disabled. */
[[nodiscard]] Vec2 frame_jitter_of(const RenderFrame& frame,
                                   const FrameHistory& history) noexcept {
    return frame.camera && frame.environment.taa_enabled
               ? frame_jitter(history.frame_index, frame.extent)
               : Vec2{};
}

/** @brief Returns true for directional lights that are part of the sky. */
[[nodiscard]] bool is_sky_light(const RenderLight& light) noexcept {
    return light.kind == LightKind::Directional && light.in_sky;
}

/** Up to the maximum number of sky lights gathered from a frame. */
struct SkyLights {
    std::array<SkyLight, max_sky_lights> lights{};
    std::size_t count{};

    /** @brief Returns the populated lights. */
    [[nodiscard]] std::span<const SkyLight> view() const noexcept {
        return std::span{lights}.first(count);
    }
};

/** @brief Collects up to the maximum number of sky lights from the frame. */
[[nodiscard]] SkyLights sky_lights_of(const RenderFrame& frame) noexcept {
    SkyLights result{};
    for (const RenderLight& light : frame.lights) {
        if (is_sky_light(light) && result.count < max_sky_lights) {
            result.lights[result.count++] = make_sky_light(light);
        }
    }
    return result;
}

/** @brief Writes the sky, star and atmosphere fields and the sky light arrays.
 */
void write_sky(FrameUniforms& uniforms, const RenderFrame& frame) noexcept {
    const RenderEnvironment& environment = frame.environment;
    uniforms.sky_model = static_cast<std::uint32_t>(environment.sky_model);
    uniforms.sky_haze = environment.sky_haze;
    uniforms.star_energy = environment.star_energy;
    uniforms.star_axis = environment.star_axis;
    uniforms.star_rotation_cos = std::cos(radians(environment.star_rotation));
    uniforms.star_rotation_sin = std::sin(radians(environment.star_rotation));
    const AtmosphereParameters atmosphere = make_atmosphere_parameters(frame);
    uniforms.sky_altitude = atmosphere.altitude_km;
    uniforms.atmosphere_rayleigh = atmosphere.rayleigh;
    uniforms.atmosphere_rayleigh_height = atmosphere.rayleigh_height_km;
    uniforms.atmosphere_ozone = atmosphere.ozone;
    uniforms.atmosphere_mie_scattering =
        atmosphere.mie_scattering * atmosphere.haze;
    uniforms.atmosphere_ground = atmosphere.ground_km;
    uniforms.atmosphere_top = atmosphere.top_km;
    uniforms.atmosphere_mie_height = atmosphere.mie_height_km;
    uniforms.atmosphere_mie_extinction =
        atmosphere.mie_extinction * atmosphere.haze;
    uniforms.atmosphere_mie_g = atmosphere.mie_g;
    const SkyLights sky_lights = sky_lights_of(frame);
    const std::span<const SkyLight> lights = sky_lights.view();
    uniforms.sky_light_count = static_cast<std::uint32_t>(lights.size());
    for (std::size_t index = 0; index < lights.size(); ++index) {
        const SkyLight& light = lights[index];
        uniforms.sky_light_direction[index] = {
            light.direction.x, light.direction.y, light.direction.z,
            light.angular_radius};
        uniforms.sky_light_radiance[index] = {
            light.radiance.x, light.radiance.y, light.radiance.z, 0.0F};
    }
}

/** @brief Writes the cloud fields and cloud shadow direction; leaves them zero
 * when clouds are disabled. */
void write_clouds(FrameUniforms& uniforms, const RenderFrame& frame,
                  const FrameHistory& history) noexcept {
    const Clouds& clouds = frame.environment.clouds;
    if (!clouds.enabled) {
        return;
    }
    uniforms.clouds_enabled = 1U;
    uniforms.cloud_coverage = clouds.coverage;
    uniforms.cloud_density = clouds.density;
    uniforms.cloud_type = clouds.type;
    uniforms.cloud_bottom = clouds.bottom * 0.001F;
    uniforms.cloud_thickness = clouds.thickness * 0.001F;
    uniforms.cloud_erosion = clouds.erosion;
    uniforms.cloud_shadow_strength = clouds.shadow;
    uniforms.cloud_offset = history.cloud_offset;
    uniforms.cloud_motion = history.cloud_motion;
    uniforms.cloud_shadow_extent = clouds.shadow_extent;
    uniforms.cloud_shape_scale = clouds.shape_scale;
    uniforms.cloud_detail_scale = clouds.detail_scale;
    uniforms.cloud_weather_scale = clouds.weather_scale;
    uniforms.cloud_extinction_scale = clouds.extinction;
    uniforms.cloud_forward_g = clouds.forward_scattering;
    uniforms.cloud_back_g = clouds.back_scattering;
    uniforms.cloud_back_weight = clouds.back_weight;
    uniforms.cloud_sun_scale = clouds.sun_scale;
    uniforms.cloud_ambient_scale = clouds.ambient_scale;
    uniforms.cloud_shadow_origin = cloud_shadow_origin(frame);
    uniforms.cloud_history_valid = history.cloud_history_valid ? 1U : 0U;
    for (const RenderLight& light : frame.lights) {
        if (light.cloud_shadow) {
            uniforms.cloud_shadow_enabled = 1U;
            uniforms.cloud_shadow_direction = -light.direction;
        }
    }
}

/** @brief Writes the wind, surface weather, cover map and lightning fields. */
void write_weather(FrameUniforms& uniforms, const RenderFrame& frame) noexcept {
    const Weather& weather = frame.weather;
    const SurfaceWeather& surface = weather.surface();
    uniforms.weather_wind = weather.wind();
    uniforms.snow_color = to_vec3(surface.snow_color);
    uniforms.wetness = surface.wetness;
    uniforms.puddles = surface.puddles;
    uniforms.snow_amount = surface.snow;
    uniforms.covered_wetness = surface.covered_wetness;
    uniforms.cover_extent = cover_map_extent(frame);
    uniforms.cover_origin = cover_map_origin(frame);
    uniforms.cover_base = cover_map_base(frame);
    uniforms.cover_range = cover_map_range;
    uniforms.cover_ceiling = cover_map_ceiling(frame);
    uniforms.lightning_radiance =
        to_vec3(weather.lightning().color) * weather.lightning().flash;
    uniforms.weather_flags = weather_flags(frame);
}

} // namespace

bool particles_use_cover(const RenderFrame& frame) noexcept {
    return std::ranges::any_of(
        frame.particle_fields, [](const RenderParticleField& field) {
            return field.field.cover == ParticleFieldCover::Stop;
        });
}

bool particles_are_sharp(const RenderFrame& frame) noexcept {
    const auto sharp = [](const RenderParticleStyle& style) {
        return style.layer == ParticleLayer::Sharp;
    };
    return std::ranges::any_of(frame.particle_fields,
                               [&sharp](const RenderParticleField& field) {
                                   return sharp(field.style) ||
                                          (field.impact.count > 0 &&
                                           sharp(field.impact.style));
                               }) ||
           std::ranges::any_of(
               frame.particles,
               [&frame, &sharp](const RenderParticle& particle) {
                   return particle.style < frame.particle_styles.size() &&
                          sharp(frame.particle_styles[particle.style]);
               });
}

std::uint32_t weather_flags(const RenderFrame& frame) noexcept {
    const SurfaceWeather& surface = frame.weather.surface();
    std::uint32_t flags = 0U;
    if (surface.wetness > 0.0F || surface.puddles > 0.0F ||
        surface.snow > 0.0F) {
        flags |= weather_flag_surface;
    }
    if (particles_are_sharp(frame)) {
        flags |= weather_flag_sharp;
    }
    if ((flags & weather_flag_surface) != 0U || particles_use_cover(frame)) {
        flags |= weather_flag_cover;
    }
    return flags;
}

float cover_map_extent(const RenderFrame& frame) noexcept {
    const Vec3 camera = frame.camera ? frame.camera->position : Vec3{};
    float reach = 0.0F;
    for (const RenderParticleField& field : frame.particle_fields) {
        if (field.field.cover != ParticleFieldCover::Stop) {
            continue;
        }
        reach = std::max({reach,
                          2.0F * (std::abs(field.center.x - camera.x) +
                                  (field.field.extents.x * 0.5F)),
                          2.0F * (std::abs(field.center.z - camera.z) +
                                  (field.field.extents.z * 0.5F))});
    }
    return std::clamp(std::max(frame.weather.cover_extent(), reach),
                      Weather::min_cover_extent, Weather::max_cover_extent);
}

float cover_map_ceiling(const RenderFrame& frame) noexcept {
    float ceiling = cover_map_floor;
    if (frame.world_volume.enabled) {
        ceiling = frame.world_volume.origin.y +
                  static_cast<float>(frame.world_volume.dims.y) *
                      VoxelGrid::voxel_size_meters;
    }
    for (const RenderGrid& render : frame.grids) {
        const GridDims dims = render.grid->dims();
        const Transform& transform = render.grid->transform();
        const Vec3 size{
            static_cast<float>(dims.x) * VoxelGrid::voxel_size_meters,
            static_cast<float>(dims.y) * VoxelGrid::voxel_size_meters,
            static_cast<float>(dims.z) * VoxelGrid::voxel_size_meters};
        for (std::uint32_t corner = 0; corner < 8U; ++corner) {
            const Vec3 point{(corner & 1U) != 0U ? size.x : 0.0F,
                             (corner & 2U) != 0U ? size.y : 0.0F,
                             (corner & 4U) != 0U ? size.z : 0.0F};
            ceiling = std::max(ceiling, transform_point(transform, point).y);
        }
    }
    return ceiling;
}

Vec2 cover_map_origin(const RenderFrame& frame) noexcept {
    const Vec3 centre = frame.camera ? frame.camera->position : Vec3{};
    const float extent = cover_map_extent(frame);
    const float texel = extent / static_cast<float>(cover_map_size);
    const float half = extent * 0.5F;
    return Vec2{std::floor(centre.x / texel) * texel - half,
                std::floor(centre.z / texel) * texel - half};
}

float cover_map_base(const RenderFrame& frame) noexcept {
    const float height = frame.camera ? frame.camera->position.y : 0.0F;
    return std::floor(height / cover_map_snap) * cover_map_snap -
           cover_map_below;
}

Vec3 advance_cloud_offset(Vec3 offset, const RenderFrame& frame) noexcept {
    const Clouds& clouds = frame.environment.clouds;
    if (!clouds.enabled) {
        return offset;
    }
    return offset + clouds.wind * std::max(frame.delta_seconds, 0.0F);
}

Vec2 cloud_shadow_origin(const RenderFrame& frame) noexcept {
    const Vec3 centre = frame.camera ? frame.camera->position : Vec3{};
    const float extent = frame.environment.clouds.shadow_extent;
    const float texel = extent / static_cast<float>(cloud_shadow_size);
    const float half = extent * 0.5F;
    return Vec2{std::floor(centre.x / texel) * texel - half,
                std::floor(centre.z / texel) * texel - half};
}

float auto_exposure_factor(const RenderEnvironment& environment,
                           const FrameHistory& history) noexcept {
    return environment.exposure_mode == ExposureMode::Auto &&
                   history.auto_exposure > 0.0F
               ? history.auto_exposure
               : 1.0F;
}

Mat4 jittered_view_projection(const RenderFrame& frame,
                              const FrameHistory& history) noexcept {
    if (!frame.camera) {
        return identity();
    }
    return jitter_projection(frame.camera->view_projection,
                             frame_jitter_of(frame, history));
}

Vec3 ambient_radiance(const RenderFrame& frame) noexcept {
    const RenderEnvironment& environment = frame.environment;
    if (environment.ambient_source == AmbientSource::Color) {
        return to_vec3(environment.ambient) * environment.ambient_energy;
    }
    const float clouded = environment.clouds.enabled
                              ? 1.0F - environment.clouds.ambient_dimming *
                                           environment.clouds.coverage
                              : 1.0F;
    if (environment.sky_model == SkyModel::Physical) {
        return atmosphere_ambient(make_atmosphere_parameters(frame),
                                  sky_lights_of(frame).view()) *
               (environment.sky_energy * environment.ambient_energy * clouded);
    }
    return sky_ambient(environment) * (environment.ambient_energy * clouded);
}

float adapt_exposure(float current, const ExposureSample& sample,
                     const AutoExposure& settings) noexcept {
    const float target =
        std::clamp(settings.key / std::exp(sample.average_log_luminance),
                   settings.minimum, settings.maximum);
    if (current <= 0.0F) {
        return target;
    }
    const float blend =
        1.0F - std::exp(-settings.speed * std::max(sample.delta_seconds, 0.0F));
    return std::exp(std::lerp(std::log(current), std::log(target), blend));
}

Vec3 sky_ambient(const RenderEnvironment& environment) noexcept {
    const Vec3 sum = to_vec3(environment.sky_top) +
                     to_vec3(environment.sky_horizon) * 2.0F +
                     to_vec3(environment.sky_ground);
    return sum * (0.25F * environment.sky_energy);
}

FrameUniforms make_frame_uniforms(const RenderFrame& frame,
                                  const FrameHistory& history,
                                  std::uint32_t grid_count) noexcept {
    FrameUniforms uniforms{};
    uniforms.view_projection = jittered_view_projection(frame, history);
    uniforms.prev_view_projection = history.view_projection;
    if (frame.camera) {
        const RenderCamera& camera = *frame.camera;
        uniforms.jitter = frame_jitter_of(frame, history);
        uniforms.camera_position = camera.position;
        uniforms.z_near = camera.z_near;
        uniforms.camera_right = camera.right;
        uniforms.near_half_width = camera.near_half_extents.x;
        uniforms.camera_up = camera.up;
        uniforms.near_half_height = camera.near_half_extents.y;
        uniforms.camera_forward = camera.forward;
        uniforms.orthographic = camera.orthographic ? 1U : 0U;
    }
    uniforms.prev_camera_position = history.camera_position;
    uniforms.frame_index = history.frame_index;

    const RenderEnvironment& environment = frame.environment;
    const Lightning& lightning = frame.weather.lightning();
    uniforms.ambient =
        ambient_radiance(frame) + to_vec3(lightning.color) * lightning.flash;
    const float exposure_factor = auto_exposure_factor(environment, history);
    uniforms.light_count = static_cast<std::uint32_t>(frame.lights.size());
    uniforms.sky_top = to_vec3(environment.sky_top);
    uniforms.sky_energy = environment.sky_energy;
    uniforms.sky_horizon = to_vec3(environment.sky_horizon);
    uniforms.exposure = environment.exposure * exposure_factor;
    uniforms.sky_ground = to_vec3(environment.sky_ground);
    uniforms.tonemapper = static_cast<std::uint32_t>(environment.tonemapper);
    uniforms.extent = {frame.extent.width, frame.extent.height};
    uniforms.grid_count = grid_count;
    uniforms.history_limit = history.history_limit;
    uniforms.voxel_size = VoxelGrid::voxel_size_meters;
    uniforms.ao_distance = environment.ao_distance;
    uniforms.ao_rays = environment.ao_enabled ? ambient_occlusion_rays : 0U;
    uniforms.background_mode =
        static_cast<std::uint32_t>(environment.background_mode);
    uniforms.background_color = to_vec3(environment.background);
    uniforms.ao_intensity = environment.ao_intensity;
    uniforms.shadow_softness =
        environment.soft_shadows_enabled ? environment.shadow_softness : 0.0F;
    uniforms.taa_enabled = environment.taa_enabled ? 1U : 0U;
    uniforms.taa_history_weight = environment.taa_history_weight;
    uniforms.bloom_enabled = environment.bloom_enabled ? 1U : 0U;
    uniforms.bloom_threshold = environment.bloom_threshold / exposure_factor;
    uniforms.bloom_intensity = environment.bloom_intensity;
    uniforms.world_origin = frame.world_volume.origin;
    uniforms.world_enabled = frame.world_volume.enabled ? 1U : 0U;
    uniforms.world_dims = {frame.world_volume.dims.x, frame.world_volume.dims.y,
                           frame.world_volume.dims.z};
    uniforms.light_words =
        std::max<std::uint32_t>((frame.lights.size() + 31) / 32, 1);
    uniforms.tile_count_x =
        (frame.extent.width + light_tile_size - 1) / light_tile_size;
    const Fog& fog = environment.fog;
    uniforms.fog_color = to_vec3(fog.color);
    uniforms.fog_density = fog.density;
    uniforms.fog_height = fog.height;
    uniforms.fog_falloff = fog.falloff;
    uniforms.fog_anisotropy = fog.anisotropy;
    uniforms.fog_distance = fog.distance;
    uniforms.fog_ambient = fog.ambient;
    uniforms.fog_enabled = fog.enabled && fog.density > 0.0F ? 1U : 0U;
    write_sky(uniforms, frame);
    write_clouds(uniforms, frame, history);
    write_weather(uniforms, frame);
    return uniforms;
}

GpuPaletteEntry make_gpu_palette_entry(const Material& material) noexcept {
    GpuPaletteEntry entry{};
    entry.color = material.color;
    entry.emissive = std::max(material.emissive, 0.0F);
    entry.roughness = std::clamp(material.roughness, 0.02F, 1.0F);
    entry.metallic = std::clamp(material.metallic, 0.0F, 1.0F);
    entry.transmission = std::clamp(material.transmission, 0.0F, 1.0F);
    return entry;
}

GpuLight make_gpu_light(const RenderLight& light) noexcept {
    GpuLight gpu{};
    gpu.position = light.position;
    gpu.kind = static_cast<std::uint32_t>(light.kind);
    gpu.direction = light.direction;
    gpu.range = light.range;
    const Vec3 radiance = to_vec3(light.color) * light.energy;
    gpu.radiance = Vec3{radiance.x * light.transmittance.x,
                        radiance.y * light.transmittance.y,
                        radiance.z * light.transmittance.z};
    gpu.inv_range_sq =
        light.range > 0.0F ? 1.0F / (light.range * light.range) : 0.0F;
    gpu.spot_scale = 0.0F;
    gpu.spot_offset = 1.0F;
    if (light.kind == LightKind::Spot) {
        const SpotCone cone =
            make_spot_cone(light.spot_angle_degrees, light.spot_angle_blend);
        gpu.spot_scale = cone.scale;
        gpu.spot_offset = cone.offset;
    }
    gpu.source_radius = light.source_radius;
    gpu.flags = (light.shadow ? light_flag_shadow : 0U) |
                (light.lights_scene ? light_flag_lights_scene : 0U) |
                (light.in_sky ? light_flag_in_sky : 0U) |
                (light.cloud_shadow ? light_flag_cloud_shadow : 0U);
    return gpu;
}

} // namespace voxel
