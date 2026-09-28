#include "renderer/atmosphere.hpp"
#include "renderer/voxel_constants.hpp"
#include "scene/render_frame.hpp"
#include "tests/check.hpp"

#include <array>
#include <cmath>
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
    DirectionalLight& sun = scene.directional_light(sun_handle);
    sun.set_direction(Vec3{0.0F, -1.0F, -1.0F});
    const DirectionalLightHandle fill_handle = scene.create_directional_light();
    DirectionalLight& fill = scene.directional_light(fill_handle);
    fill.set_direction(Vec3{0.0F, 1.0F, 0.0F});
    fill.set_sky_mode(SkyMode::LightOnly);

    RenderFrame frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.lights[0].lights_scene);
    VOXEL_CHECK(frame.lights[0].transmittance.x < 1.0F);
    VOXEL_CHECK(approx(frame.lights[1].transmittance, Vec3{1.0F, 1.0F, 1.0F}));
    const FrameUniforms day = make_frame_uniforms(frame, FrameHistory{}, 0);
    VOXEL_CHECK(day.sky_model == 1U);
    VOXEL_CHECK(day.sky_light_count == 1U);
    VOXEL_CHECK(approx(day.sky_light_direction[0][1], std::sqrt(0.5F)));
    VOXEL_CHECK(day.ambient.z > 0.0F);

    sun.set_direction(Vec3{0.0F, 1.0F, -1.0F});
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(!frame.lights[0].lights_scene && frame.lights[0].in_sky);
    VOXEL_CHECK(approx(make_gpu_light(frame.lights[0]).radiance, Vec3{}));
    const FrameUniforms night = make_frame_uniforms(frame, FrameHistory{}, 0);
    VOXEL_CHECK(night.sky_light_count == 1U);
    VOXEL_CHECK(night.ambient.z < 0.01F * day.ambient.z);

    scene.environment().set_sky_model(SkyModel::Gradient);
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.lights[0].lights_scene);
    VOXEL_CHECK(approx(frame.lights[0].transmittance, Vec3{1.0F, 1.0F, 1.0F}));
}

void test_auto_exposure() {
    const AutoExposure settings{0.25F, 8.0F, 2.0F};
    const float grey = std::log(auto_exposure_key);
    VOXEL_CHECK(approx(
        adapt_exposure(0.0F, ExposureSample{grey, 0.0F}, settings), 1.0F));
    VOXEL_CHECK(approx(
        adapt_exposure(0.0F, ExposureSample{grey + 10.0F, 0.0F}, settings),
        0.25F));
    VOXEL_CHECK(approx(
        adapt_exposure(0.0F, ExposureSample{grey - 10.0F, 0.0F}, settings),
        8.0F));
    VOXEL_CHECK(approx(
        adapt_exposure(2.0F, ExposureSample{grey, 0.0F}, settings), 2.0F));
    const float step =
        adapt_exposure(2.0F, ExposureSample{grey, 0.5F}, settings);
    VOXEL_CHECK(step < 2.0F && step > 1.0F);
    VOXEL_CHECK(approx(
        adapt_exposure(2.0F, ExposureSample{grey, 100.0F}, settings), 1.0F));

    Scene scene;
    scene.environment().set_exposure(0.5F);
    scene.environment().set_bloom_threshold(2.0F);
    FrameHistory history{};
    history.auto_exposure = 4.0F;
    RenderFrame frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(approx(make_frame_uniforms(frame, history, 0).exposure, 0.5F));
    scene.environment().set_exposure_mode(ExposureMode::Auto);
    frame = build_render_frame(scene, Extent{8, 8});
    const FrameUniforms uniforms = make_frame_uniforms(frame, history, 0);
    VOXEL_CHECK(approx(uniforms.exposure, 2.0F));
    VOXEL_CHECK(approx(uniforms.bloom_threshold, 0.5F));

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

} // namespace

void test_atmosphere() {
    test_transmittance();
    test_sky_radiance();
    test_physical_sky_frame();
    test_auto_exposure();
}

} // namespace voxel::test
