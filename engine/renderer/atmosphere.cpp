#include "renderer/atmosphere.hpp"

#include <algorithm>
#include <cmath>
#include <numbers>

namespace voxel {

namespace {

constexpr int view_steps = 16;
constexpr int light_steps = 6;
constexpr int transmittance_steps = 32;
constexpr int ambient_directions = 32;
constexpr float ambient_sky_weight = 0.75F;
constexpr float inverse_pi = std::numbers::inv_pi_v<float>;

/** Ray march settings: step count and the atmosphere being marched. */
struct March {
    int steps{};
    const AtmosphereParameters* atmosphere{};
};

/** Relative Rayleigh, Mie and ozone densities at one altitude. */
struct Density {
    float rayleigh{};
    float mie{};
    float ozone{};
};

/** @brief Component-wise product of two vectors. */
[[nodiscard]] Vec3 multiply(Vec3 a, Vec3 b) noexcept {
    return Vec3{a.x * b.x, a.y * b.y, a.z * b.z};
}

/** @brief Component-wise exponential. */
[[nodiscard]] Vec3 exp_of(Vec3 a) noexcept {
    return Vec3{std::exp(a.x), std::exp(a.y), std::exp(a.z)};
}

/** @brief Densities at an altitude: exponential falloff for Rayleigh and Mie, a
 * triangular profile for ozone. */
[[nodiscard]] Density density_at(const AtmosphereParameters& atmosphere,
                                 float altitude_km) noexcept {
    return Density{std::exp(-altitude_km / atmosphere.rayleigh_height_km),
                   std::exp(-altitude_km / atmosphere.mie_height_km),
                   std::max(0.0F, 1.0F - std::abs(altitude_km -
                                                  atmosphere_ozone_centre_km) /
                                             atmosphere_ozone_half_width_km)};
}

/** @brief Total extinction coefficient for the given densities, with Mie scaled
 * by haze. */
[[nodiscard]] Vec3 extinction_of(const AtmosphereParameters& atmosphere,
                                 const Density& density) noexcept {
    const float mie = atmosphere.mie_extinction * atmosphere.haze * density.mie;
    return atmosphere.rayleigh * density.rayleigh + Vec3{mie, mie, mie} +
           atmosphere.ozone * density.ozone;
}

/** @brief Extinction at a point given relative to the planet centre. */
[[nodiscard]] Vec3 extinction_at(const AtmosphereParameters& atmosphere,
                                 Vec3 point) noexcept {
    return extinction_of(
        atmosphere,
        density_at(atmosphere, length(point) - atmosphere.ground_km));
}

/**
 * @brief Distance along the ray to the planet surface, or -1 when the ray
 * points up or misses.
 * @param radius Distance of the origin from the planet centre.
 * @param mu Cosine of the ray's angle from the local zenith.
 */
[[nodiscard]] float ground_distance(const AtmosphereParameters& atmosphere,
                                    float radius, float mu) noexcept {
    if (mu >= 0.0F) {
        return -1.0F;
    }
    const float height = radius - atmosphere.ground_km;
    const float projected = radius * mu;
    const float discriminant =
        projected * projected - height * (radius + atmosphere.ground_km);
    if (discriminant < 0.0F) {
        return -1.0F;
    }
    return -projected - std::sqrt(discriminant);
}

/** @brief Distance along the ray to the top of the atmosphere, never negative.
 */
[[nodiscard]] float top_distance(const AtmosphereParameters& atmosphere,
                                 float radius, float mu) noexcept {
    const float projected = radius * mu;
    const float discriminant =
        projected * projected +
        (atmosphere.top_km - radius) * (atmosphere.top_km + radius);
    return std::max(-projected + std::sqrt(std::max(discriminant, 0.0F)), 0.0F);
}

/** @brief Integrates extinction along a segment with midpoint steps. */
[[nodiscard]] Vec3 optical_depth(Vec3 origin, Vec3 direction, float distance,
                                 const March& march) noexcept {
    const float step = distance / static_cast<float>(march.steps);
    Vec3 depth{};
    for (int index = 0; index < march.steps; ++index) {
        const Vec3 point =
            origin + direction * (step * (static_cast<float>(index) + 0.5F));
        depth = depth + extinction_at(*march.atmosphere, point) * step;
    }
    return depth;
}

/** @brief Transmittance from a point to the top of the atmosphere along a
 * direction; zero when the ground blocks it. */
[[nodiscard]] Vec3 transmittance_from(Vec3 origin, Vec3 direction,
                                      const March& march) noexcept {
    const float radius = length(origin);
    const float mu = dot(origin, direction) / radius;
    if (ground_distance(*march.atmosphere, radius, mu) >= 0.0F) {
        return Vec3{};
    }
    return exp_of(-optical_depth(
        origin, direction, top_distance(*march.atmosphere, radius, mu), march));
}

/** @brief Rayleigh phase function for the cosine of the scattering angle. */
[[nodiscard]] float rayleigh_phase(float mu) noexcept {
    return 3.0F / (16.0F * std::numbers::pi_v<float>)*(1.0F + mu * mu);
}

/** @brief Cornette-Shanks Mie phase function for the cosine of the scattering
 * angle and anisotropy g. */
[[nodiscard]] float mie_phase(float mu, float g) noexcept {
    const float g2 = g * g;
    const float denominator = 1.0F + g2 - 2.0F * g * mu;
    return 3.0F / (8.0F * std::numbers::pi_v<float>)*(1.0F - g2) *
           (1.0F + mu * mu) /
           ((2.0F + g2) * denominator * std::sqrt(denominator));
}

/** @brief Viewer position above the planet centre on the +Y axis. */
[[nodiscard]] Vec3
view_origin(const AtmosphereParameters& atmosphere) noexcept {
    return Vec3{0.0F, atmosphere.ground_km + atmosphere.altitude_km, 0.0F};
}

/** @brief Irradiance on an upward-facing ground normal at a point, summed over
 * lights attenuated by atmospheric transmittance. */
[[nodiscard]] Vec3
ground_irradiance(const AtmosphereParameters& atmosphere, Vec3 point,
                  std::span<const SkyLight> lights) noexcept {
    const Vec3 normal = normalize(point);
    Vec3 irradiance{};
    for (const SkyLight& light : lights) {
        const float cosine = std::max(dot(normal, light.direction), 0.0F);
        if (cosine <= 0.0F) {
            continue;
        }
        irradiance =
            irradiance +
            multiply(light.radiance,
                     transmittance_from(point, light.direction,
                                        March{light_steps, &atmosphere})) *
                cosine;
    }
    return irradiance;
}

} // namespace

AtmosphereParameters
make_atmosphere_parameters(const RenderFrame& frame) noexcept {
    const RenderEnvironment& environment = frame.environment;
    const Atmosphere& authored = environment.atmosphere;
    const Color ground = environment.sky_ground;
    AtmosphereParameters result{};
    result.altitude_km =
        atmosphere_altitude_km(frame.camera ? frame.camera->position.y : 0.0F);
    result.haze = environment.sky_haze;
    result.ground_albedo = Vec3{ground.r, ground.g, ground.b};
    result.ground_km = authored.planet_radius * 0.001F;
    result.top_km = result.ground_km + authored.height * 0.001F;
    result.rayleigh =
        Vec3{atmosphere_rayleigh_scattering.x * authored.rayleigh.r,
             atmosphere_rayleigh_scattering.y * authored.rayleigh.g,
             atmosphere_rayleigh_scattering.z * authored.rayleigh.b};
    result.rayleigh_height_km = authored.rayleigh_height * 0.001F;
    result.mie_height_km = authored.mie_height * 0.001F;
    result.mie_g = authored.mie_anisotropy;
    result.ozone = atmosphere_ozone_absorption * authored.ozone;
    return result;
}

SkyLight make_sky_light(const RenderLight& light) noexcept {
    return SkyLight{-light.direction,
                    Vec3{light.color.r, light.color.g, light.color.b} *
                        light.energy,
                    std::atan(light.source_radius)};
}

float atmosphere_altitude_km(float height_meters) noexcept {
    return std::max(height_meters * 0.001F, atmosphere_min_altitude_km);
}

Vec3 atmosphere_transmittance(const AtmosphereParameters& atmosphere,
                              Vec3 direction) noexcept {
    return transmittance_from(view_origin(atmosphere), normalize(direction),
                              March{transmittance_steps, &atmosphere});
}

Vec3 sun_transmittance(const AtmosphereParameters& atmosphere,
                       const SkyLight& light) noexcept {
    const float radius = std::max(light.angular_radius, 0.01F);
    const float elevation = std::clamp(light.direction.y, -1.0F, 1.0F);
    const float t =
        std::clamp((elevation + radius) / (2.0F * radius), 0.0F, 1.0F);
    const float coverage = t * t * (3.0F - 2.0F * t);
    if (coverage <= 0.0F) {
        return Vec3{};
    }
    Vec3 direction = light.direction;
    direction.y = std::max(direction.y, 0.0F);
    return atmosphere_transmittance(atmosphere, direction) * coverage;
}

Vec3 atmosphere_radiance(const AtmosphereParameters& atmosphere,
                         std::span<const SkyLight> lights,
                         Vec3 direction) noexcept {
    direction = normalize(direction);
    const Vec3 origin = view_origin(atmosphere);
    const float radius = origin.y;
    const float mu = direction.y;
    const float ground = ground_distance(atmosphere, radius, mu);
    const bool hits_ground = ground >= 0.0F;
    const float distance =
        hits_ground ? ground : top_distance(atmosphere, radius, mu);
    Vec3 transmittance{1.0F, 1.0F, 1.0F};
    Vec3 radiance{};
    float previous = 0.0F;
    for (int index = 0; index < view_steps; ++index) {
        const float u =
            static_cast<float>(index + 1) / static_cast<float>(view_steps);
        const float t = distance * u * u;
        const float step = t - previous;
        const Vec3 point = origin + direction * (previous + step * 0.5F);
        previous = t;
        const Density density =
            density_at(atmosphere, length(point) - atmosphere.ground_km);
        const Vec3 extinction = extinction_of(atmosphere, density);
        Vec3 scattering{};
        for (const SkyLight& light : lights) {
            const float cosine = dot(direction, light.direction);
            const Vec3 lit =
                multiply(light.radiance,
                         transmittance_from(point, light.direction,
                                            March{light_steps, &atmosphere}));
            const float mie = atmosphere.mie_scattering * atmosphere.haze *
                              density.mie * mie_phase(cosine, atmosphere.mie_g);
            scattering =
                scattering +
                multiply(lit, atmosphere.rayleigh * (density.rayleigh *
                                                     rayleigh_phase(cosine)) +
                                  Vec3{mie, mie, mie});
        }
        const Vec3 step_transmittance = exp_of(-extinction * step);
        const Vec3 absorbed{
            (1.0F - step_transmittance.x) / std::max(extinction.x, 1e-9F),
            (1.0F - step_transmittance.y) / std::max(extinction.y, 1e-9F),
            (1.0F - step_transmittance.z) / std::max(extinction.z, 1e-9F)};
        radiance =
            radiance + multiply(multiply(transmittance, scattering), absorbed);
        transmittance = multiply(transmittance, step_transmittance);
    }
    radiance = radiance * atmosphere_sky_gain;
    if (hits_ground) {
        const Vec3 point = origin + direction * distance;
        radiance =
            radiance +
            multiply(transmittance,
                     multiply(atmosphere.ground_albedo,
                              ground_irradiance(atmosphere, point, lights)) *
                         inverse_pi);
    }
    return radiance;
}

Vec3 atmosphere_ambient(const AtmosphereParameters& atmosphere,
                        std::span<const SkyLight> lights) noexcept {
    const float golden_angle =
        std::numbers::pi_v<float> * (3.0F - std::sqrt(5.0F));
    Vec3 sky{};
    for (int index = 0; index < ambient_directions; ++index) {
        const float y = (static_cast<float>(index) + 0.5F) /
                        static_cast<float>(ambient_directions);
        const float ring = std::sqrt(1.0F - y * y);
        const float angle = golden_angle * static_cast<float>(index);
        sky = sky + atmosphere_radiance(atmosphere, lights,
                                        Vec3{ring * std::cos(angle), y,
                                             ring * std::sin(angle)});
    }
    sky = sky / static_cast<float>(ambient_directions);
    const Vec3 ground_point = view_origin(atmosphere);
    const Vec3 ground_light =
        ground_irradiance(atmosphere, ground_point, lights) * inverse_pi + sky;
    const Vec3 ground = multiply(atmosphere.ground_albedo, ground_light);
    return sky * ambient_sky_weight + ground * (1.0F - ambient_sky_weight);
}

} // namespace voxel
