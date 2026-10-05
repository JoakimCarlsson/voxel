#include "renderer/atmosphere.hpp"

#include "renderer/atmosphere_bridge.hpp"

#include <type_traits>

namespace voxel {

static_assert(sizeof(AtmosphereParameters) == 72);
static_assert(sizeof(SkyLight) == 28);
static_assert(sizeof(Atmosphere) == 36);
static_assert(std::is_standard_layout_v<AtmosphereParameters>);
static_assert(std::is_standard_layout_v<SkyLight>);

AtmosphereParameters
make_atmosphere_parameters(const RenderFrame& frame) noexcept {
    const RenderEnvironment& environment = frame.environment;
    AtmosphereParameters result{};
    voxel_atmosphere_parameters(frame.camera ? frame.camera->position.y : 0.0F,
                                environment.sky_haze, &environment.sky_ground.r,
                                &environment.atmosphere, &result);
    return result;
}

SkyLight make_sky_light(const RenderLight& light) noexcept {
    SkyLight result{};
    voxel_sky_light(&light.direction.x, &light.color.r, light.energy,
                    light.source_radius, &result);
    return result;
}

Vec3 atmosphere_transmittance(const AtmosphereParameters& atmosphere,
                              Vec3 direction) noexcept {
    Vec3 result{};
    voxel_atmosphere_transmittance(&atmosphere, &direction.x, &result.x);
    return result;
}

Vec3 sun_transmittance(const AtmosphereParameters& atmosphere,
                       const SkyLight& light) noexcept {
    Vec3 result{};
    voxel_atmosphere_sun_transmittance(&atmosphere, &light, &result.x);
    return result;
}

Vec3 atmosphere_radiance(const AtmosphereParameters& atmosphere,
                         std::span<const SkyLight> lights,
                         Vec3 direction) noexcept {
    Vec3 result{};
    voxel_atmosphere_radiance(&atmosphere, lights.data(), lights.size(),
                              &direction.x, &result.x);
    return result;
}

Vec3 atmosphere_ambient(const AtmosphereParameters& atmosphere,
                        std::span<const SkyLight> lights) noexcept {
    Vec3 result{};
    voxel_atmosphere_ambient(&atmosphere, lights.data(), lights.size(),
                             &result.x);
    return result;
}

} // namespace voxel
