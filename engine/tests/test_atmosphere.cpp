#include "renderer/atmosphere.hpp"
#include "scene/render_frame.hpp"
#include "tests/check.hpp"

#include <array>
#include <cmath>
#include <memory>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] SkyLight sun_at(float elevation_degrees) noexcept {
    const float elevation = radians(elevation_degrees);
    return SkyLight{Vec3{0.0F, std::sin(elevation), -std::cos(elevation)},
                    Vec3{1.0F, 1.0F, 1.0F}, radians(0.5F)};
}

void test_transmittance() {
    const AtmosphereParameters air{};
    const Vec3 zenith = sun_transmittance(air, sun_at(90.0F));
    const Vec3 low = sun_transmittance(air, sun_at(3.0F));
    VOXEL_CHECK(zenith.x > 0.8F && zenith.z > 0.6F);
    VOXEL_CHECK(zenith.x > zenith.z);
    VOXEL_CHECK(low.x < zenith.x && low.z < zenith.z);
    VOXEL_CHECK(low.x > low.y && low.y > low.z);
    VOXEL_CHECK(approx(sun_transmittance(air, sun_at(-5.0F)), Vec3{}));
    AtmosphereParameters hazy{};
    hazy.haze = 4.0F;
    VOXEL_CHECK(sun_transmittance(hazy, sun_at(10.0F)).x <
                sun_transmittance(air, sun_at(10.0F)).x);
}

void test_sky_radiance() {
    const AtmosphereParameters air{};
    const std::array noon{sun_at(60.0F)};
    const Vec3 zenith = atmosphere_radiance(air, noon, Vec3{0.0F, 1.0F, 0.0F});
    VOXEL_CHECK(zenith.z > zenith.y && zenith.y > zenith.x);
    const std::array set{sun_at(-4.0F)};
    const Vec3 dusk = atmosphere_radiance(air, set, Vec3{0.0F, 0.05F, -1.0F});
    VOXEL_CHECK(dusk.x > 0.0F);
    VOXEL_CHECK(dusk.x + dusk.y + dusk.z < zenith.x + zenith.y + zenith.z);
    const std::array night{sun_at(-30.0F)};
    const Vec3 dark = atmosphere_ambient(air, night);
    const Vec3 bright = atmosphere_ambient(air, noon);
    VOXEL_CHECK(dark.x + dark.y + dark.z <
                0.01F * (bright.x + bright.y + bright.z));
    VOXEL_CHECK(
        approx(atmosphere_radiance(air, {}, Vec3{0.0F, 1.0F, 0.0F}), Vec3{}));
}

void test_physical_sky_frame() {
    Scene scene;
    scene.environment().set_sky_model(SkyModel::Physical);
    const DirectionalLightHandle sun_handle = scene.create_directional_light();
    const DirectionalLightHandle fill_handle = scene.create_directional_light();
    scene.directional_light(sun_handle).set_direction(Vec3{0.0F, -1.0F, -1.0F});
    scene.directional_light(fill_handle).set_direction(Vec3{0.0F, 1.0F, 0.0F});
    scene.directional_light(fill_handle).set_sky_mode(SkyMode::LightOnly);

    RenderFrame frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.lights[0].lights_scene);
    VOXEL_CHECK(frame.lights[0].transmittance.x < 1.0F);
    VOXEL_CHECK(approx(frame.lights[1].transmittance, Vec3{1.0F, 1.0F, 1.0F}));

    scene.directional_light(sun_handle).set_direction(Vec3{0.0F, 1.0F, -1.0F});
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(!frame.lights[0].lights_scene && frame.lights[0].in_sky);

    scene.environment().set_sky_model(SkyModel::Gradient);
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.lights[0].lights_scene);
    VOXEL_CHECK(approx(frame.lights[0].transmittance, Vec3{1.0F, 1.0F, 1.0F}));
}

void test_auto_exposure() {
    Scene scene;
    scene.environment().set_exposure(0.5F);
    scene.environment().set_bloom_threshold(2.0F);
    scene.environment().set_exposure_mode(ExposureMode::Auto);
    const RenderFrame frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.environment.exposure_mode == ExposureMode::Auto);

    scene.environment().set_auto_exposure(AutoExposure{4.0F, 1.0F, -1.0F});
    VOXEL_CHECK(approx(scene.environment().auto_exposure().maximum, 4.0F));
    VOXEL_CHECK(approx(scene.environment().auto_exposure().speed, 0.0F));
    scene.environment().set_sky_haze(-1.0F);
    VOXEL_CHECK(approx(scene.environment().sky_haze(), 0.0F));
    scene.environment().set_star_axis(Vec3{0.0F, 3.0F, 4.0F});
    VOXEL_CHECK(
        approx(scene.environment().star_axis(), Vec3{0.0F, 0.6F, 0.8F}));
    scene.environment().set_star_axis(Vec3{});
    VOXEL_CHECK(
        approx(scene.environment().star_axis(), Vec3{1.0F, 0.0F, 0.0F}));
    scene.environment().set_star_energy(-1.0F);
    VOXEL_CHECK(approx(scene.environment().star_energy(), 0.0F));
}

void test_clouds() {
    Scene scene;
    scene.environment().set_clouds(Clouds{.enabled = true,
                                          .coverage = 2.0F,
                                          .density = -1.0F,
                                          .type = 0.5F,
                                          .bottom = 1500.0F,
                                          .thickness = 10.0F,
                                          .erosion = 1.0F,
                                          .wind = Vec3{10.0F, 0.0F, -5.0F},
                                          .shadow = 0.5F});
    const Clouds& clouds = scene.environment().clouds();
    VOXEL_CHECK(approx(clouds.coverage, 1.0F));
    VOXEL_CHECK(approx(clouds.density, 0.0F));
    VOXEL_CHECK(approx(clouds.thickness, 100.0F));
    Clouds settings = clouds;
    settings.coverage = 0.5F;
    settings.density = 1.0F;
    settings.thickness = 2000.0F;
    scene.environment().set_clouds(settings);

    const DirectionalLightHandle sun_handle = scene.create_directional_light();
    scene.directional_light(sun_handle).set_direction(Vec3{0.0F, -1.0F, -1.0F});
    scene.directional_light(sun_handle).set_energy(3.0F);
    const DirectionalLightHandle moon_handle = scene.create_directional_light();
    scene.directional_light(moon_handle).set_direction(Vec3{0.0F, -1.0F, 1.0F});
    scene.directional_light(moon_handle).set_energy(0.1F);

    RenderFrame frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.lights[0].cloud_shadow);
    VOXEL_CHECK(!frame.lights[1].cloud_shadow);

    settings.enabled = false;
    scene.environment().set_clouds(settings);
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(!frame.lights[0].cloud_shadow);
}

void test_configurable_look() {
    AtmosphereParameters earth{};
    AtmosphereParameters red = earth;
    red.rayleigh = Vec3{earth.rayleigh.z, earth.rayleigh.y, earth.rayleigh.x};
    const std::array noon{sun_at(60.0F)};
    const Vec3 blue_sky =
        atmosphere_radiance(earth, noon, Vec3{0.0F, 1.0F, 0.0F});
    const Vec3 red_sky = atmosphere_radiance(red, noon, Vec3{0.0F, 1.0F, 0.0F});
    VOXEL_CHECK(blue_sky.z > blue_sky.x);
    VOXEL_CHECK(red_sky.x > red_sky.z);
    AtmosphereParameters thin = earth;
    thin.top_km = thin.ground_km + 10.0F;
    VOXEL_CHECK(sun_transmittance(thin, sun_at(5.0F)).z >
                sun_transmittance(earth, sun_at(5.0F)).z);

    Scene scene;
    scene.environment().set_sky_model(SkyModel::Physical);
    scene.environment().set_atmosphere(
        Atmosphere{.planet_radius = 3390000.0F,
                   .height = -5.0F,
                   .rayleigh = Color{-1.0F, 1.0F, 2.0F},
                   .mie_anisotropy = 2.0F});
    const Atmosphere& atmosphere = scene.environment().atmosphere();
    VOXEL_CHECK(approx(atmosphere.height, 100.0F));
    VOXEL_CHECK(approx(atmosphere.rayleigh.r, 0.0F));
    VOXEL_CHECK(approx(atmosphere.mie_anisotropy, 0.95F));
    scene.environment().set_atmosphere(Atmosphere{.planet_radius = 3390000.0F});
    RenderFrame frame = build_render_frame(scene, Extent{8, 8});
    const AtmosphereParameters mars = make_atmosphere_parameters(frame);
    VOXEL_CHECK(approx(mars.ground_km, 3390.0F, 1e-2F));
    VOXEL_CHECK(approx(mars.top_km, 3490.0F, 1e-2F));

    Clouds clouds{};
    clouds.enabled = true;
    clouds.shape_scale = 1.0F;
    clouds.forward_scattering = 2.0F;
    clouds.shadow_extent = 2048.0F;
    scene.environment().set_clouds(clouds);
    VOXEL_CHECK(approx(scene.environment().clouds().shape_scale, 10.0F));
    VOXEL_CHECK(approx(scene.environment().clouds().forward_scattering, 0.95F));
    const DirectionalLightHandle sun_handle = scene.create_directional_light();
    scene.directional_light(sun_handle).set_direction(Vec3{0.0F, -1.0F, 0.0F});
    const DirectionalLightHandle moon_handle = scene.create_directional_light();
    scene.directional_light(moon_handle).set_direction(Vec3{0.0F, -1.0F, 1.0F});
    scene.directional_light(moon_handle).set_energy(0.05F);
    scene.directional_light(sun_handle).set_cloud_shadow_enabled(false);
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(!frame.lights[0].cloud_shadow);
    VOXEL_CHECK(frame.lights[1].cloud_shadow);

    auto map = std::make_shared<Image>();
    map->width = 2;
    map->height = 2;
    map->pixels.assign(16, 255);
    scene.environment().set_cloud_weather_map(map);
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.environment.cloud_weather_map == map);
}

} // namespace

void test_atmosphere() {
    test_transmittance();
    test_sky_radiance();
    test_physical_sky_frame();
    test_auto_exposure();
    test_clouds();
    test_configurable_look();
}

} // namespace voxel::test
