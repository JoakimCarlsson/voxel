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

struct SkyLight {
    Vec3 direction{};
    Vec3 radiance{};
    float angular_radius{};
};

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

[[nodiscard]] AtmosphereParameters
make_atmosphere_parameters(const RenderFrame& frame) noexcept;
[[nodiscard]] SkyLight make_sky_light(const RenderLight& light) noexcept;
[[nodiscard]] float atmosphere_altitude_km(float height_meters) noexcept;
[[nodiscard]] Vec3
atmosphere_transmittance(const AtmosphereParameters& atmosphere,
                         Vec3 direction) noexcept;
[[nodiscard]] Vec3 sun_transmittance(const AtmosphereParameters& atmosphere,
                                     const SkyLight& light) noexcept;
[[nodiscard]] Vec3 atmosphere_radiance(const AtmosphereParameters& atmosphere,
                                       std::span<const SkyLight> lights,
                                       Vec3 direction) noexcept;
[[nodiscard]] Vec3
atmosphere_ambient(const AtmosphereParameters& atmosphere,
                   std::span<const SkyLight> lights) noexcept;

} // namespace voxel
