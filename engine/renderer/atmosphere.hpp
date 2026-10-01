#pragma once

#include "renderer/render_frame.hpp"

#include <span>
#include <voxel/math.hpp>

namespace voxel {

inline constexpr float atmosphere_ground_km = 6360.0F;
inline constexpr float atmosphere_top_km = 6460.0F;
inline constexpr Vec3 atmosphere_rayleigh_scattering{5.802e-3F, 13.558e-3F,
                                                     33.1e-3F};
inline constexpr float atmosphere_rayleigh_height_km = 8.0F;
inline constexpr float atmosphere_mie_scattering = 3.996e-3F;
inline constexpr float atmosphere_mie_extinction = 4.440e-3F;
inline constexpr float atmosphere_mie_height_km = 1.2F;
inline constexpr float atmosphere_mie_g = 0.8F;
inline constexpr Vec3 atmosphere_ozone_absorption{0.650e-3F, 1.881e-3F,
                                                  0.085e-3F};
inline constexpr float atmosphere_ozone_centre_km = 25.0F;
inline constexpr float atmosphere_ozone_half_width_km = 15.0F;
inline constexpr float atmosphere_min_altitude_km = 0.001F;
inline constexpr float atmosphere_sky_gain = 6.0F;

/** A directional light as the sky model sees it: direction toward the light,
 * radiance and angular radius in radians. */
struct SkyLight {
    Vec3 direction{};
    Vec3 radiance{};
    float angular_radius{};
};

/** Planet, scattering and viewer parameters for the sky model, in kilometres
 * with defaults from the atmosphere constants. */
struct AtmosphereParameters {
    float altitude_km{atmosphere_min_altitude_km};
    float haze{1.0F};
    Vec3 ground_albedo{};
    float ground_km{atmosphere_ground_km};
    float top_km{atmosphere_top_km};
    Vec3 rayleigh{atmosphere_rayleigh_scattering};
    float rayleigh_height_km{atmosphere_rayleigh_height_km};
    float mie_scattering{atmosphere_mie_scattering};
    float mie_extinction{atmosphere_mie_extinction};
    float mie_height_km{atmosphere_mie_height_km};
    float mie_g{atmosphere_mie_g};
    Vec3 ozone{atmosphere_ozone_absorption};
};

/** @brief Builds sky parameters from the frame's authored atmosphere,
 * environment haze and ground colour, and the camera altitude. */
[[nodiscard]] AtmosphereParameters
make_atmosphere_parameters(const RenderFrame& frame) noexcept;
/** @brief Converts a render light to a SkyLight with direction pointing toward
 * the light. */
[[nodiscard]] SkyLight make_sky_light(const RenderLight& light) noexcept;
/** @brief Converts a height in metres to kilometres, clamped to the minimum
 * altitude. */
[[nodiscard]] float atmosphere_altitude_km(float height_meters) noexcept;
/** @brief Transmittance along a direction from the viewer to the top of the
 * atmosphere; zero when the ray hits the ground. */
[[nodiscard]] Vec3
atmosphere_transmittance(const AtmosphereParameters& atmosphere,
                         Vec3 direction) noexcept;
/** @brief Transmittance toward a light, smoothly faded to zero as the light
 * sinks below the horizon by its angular radius. */
[[nodiscard]] Vec3 sun_transmittance(const AtmosphereParameters& atmosphere,
                                     const SkyLight& light) noexcept;
/** @brief Sky radiance seen along a direction, with single scattering from
 * every light plus lit ground when the ray hits it. */
[[nodiscard]] Vec3 atmosphere_radiance(const AtmosphereParameters& atmosphere,
                                       std::span<const SkyLight> lights,
                                       Vec3 direction) noexcept;
/** @brief Ambient radiance from averaging the sky over the sphere and blending
 * in the lit ground, weighted by the sky weight. */
[[nodiscard]] Vec3
atmosphere_ambient(const AtmosphereParameters& atmosphere,
                   std::span<const SkyLight> lights) noexcept;

} // namespace voxel
