#include "scene/render_frame.hpp"
#include "tests/check.hpp"

#include <stdexcept>
#include <utility>
#include <voxel/scene.hpp>

namespace voxel::test {

namespace {

bool orthonormal(const Basis& basis) {
    return approx(length(basis.x), 1.0F) && approx(length(basis.y), 1.0F) &&
           approx(length(basis.z), 1.0F) &&
           approx(dot(basis.x, basis.y), 0.0F) &&
           approx(dot(basis.y, basis.z), 0.0F) &&
           approx(dot(basis.x, basis.z), 0.0F);
}

} // namespace

void test_light() {
    Scene scene;
    const DirectionalLightHandle sun_handle = scene.create_directional_light();
    DirectionalLight& sun = scene.directional_light(sun_handle);
    VOXEL_CHECK(sun.enabled());
    VOXEL_CHECK(sun.shadow_enabled());
    VOXEL_CHECK(approx(sun.energy(), 1.0F));
    VOXEL_CHECK(approx(sun.color().g, 1.0F));
    VOXEL_CHECK(approx(sun.angular_size(), 1.0F));
    VOXEL_CHECK(sun.sky_mode() == SkyMode::LightAndSky);
    VOXEL_CHECK(approx(sun.direction(), Vec3{0.0F, 0.0F, -1.0F}));

    sun.set_energy(-3.0F);
    VOXEL_CHECK(approx(sun.energy(), 0.0F));
    sun.set_angular_size(200.0F);
    VOXEL_CHECK(approx(sun.angular_size(), 90.0F));
    sun.set_position(Vec3{1.0F, 2.0F, 3.0F});
    sun.set_direction(Vec3{0.0F, -2.0F, 0.0F});
    VOXEL_CHECK(approx(sun.direction(), Vec3{0.0F, -1.0F, 0.0F}));
    VOXEL_CHECK(orthonormal(sun.transform().basis));
    VOXEL_CHECK(approx(sun.position(), Vec3{1.0F, 2.0F, 3.0F}));
    sun.set_direction(Vec3{-0.4F, -1.0F, -0.6F});
    VOXEL_CHECK(approx(sun.direction(), normalize(Vec3{-0.4F, -1.0F, -0.6F})));
    VOXEL_CHECK(orthonormal(sun.transform().basis));
    sun.look_at_from(Vec3{0.0F, 5.0F, 0.0F}, Vec3{0.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(sun.direction(), Vec3{0.0F, -1.0F, 0.0F}));
    VOXEL_CHECK(approx(sun.position(), Vec3{0.0F, 5.0F, 0.0F}));
    sun.look_at(Vec3{5.0F, 5.0F, 0.0F});
    VOXEL_CHECK(approx(sun.direction(), Vec3{1.0F, 0.0F, 0.0F}));

    const PointLightHandle point_handle = scene.create_point_light();
    PointLight& point = scene.point_light(point_handle);
    VOXEL_CHECK(approx(point.range(), 5.0F));
    VOXEL_CHECK(approx(point.size(), 0.0F));
    point.set_range(0.0F);
    VOXEL_CHECK(approx(point.range(), 0.001F));
    point.set_range(1e9F);
    VOXEL_CHECK(approx(point.range(), 4096.0F));
    point.set_size(-1.0F);
    VOXEL_CHECK(approx(point.size(), 0.0F));

    const SpotLightHandle spot_handle = scene.create_spot_light();
    SpotLight& spot = scene.spot_light(spot_handle);
    VOXEL_CHECK(approx(spot.angle(), 45.0F));
    VOXEL_CHECK(approx(spot.angle_blend(), 1.0F));
    spot.set_angle(200.0F);
    VOXEL_CHECK(approx(spot.angle(), 89.9F));
    spot.set_angle(0.0F);
    VOXEL_CHECK(approx(spot.angle(), 0.5F));
    spot.set_angle_blend(2.0F);
    VOXEL_CHECK(approx(spot.angle_blend(), 1.0F));
    spot.set_angle_blend(-1.0F);
    VOXEL_CHECK(approx(spot.angle_blend(), 0.0F));

    VOXEL_CHECK(scene.directional_lights().size() == 1);
    VOXEL_CHECK(scene.point_lights().size() == 1);
    VOXEL_CHECK(scene.spot_lights().size() == 1);
    VOXEL_CHECK(scene.has_point_light(point_handle));

    RenderFrame frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.lights.size() == 3);
    VOXEL_CHECK(frame.lights[0].kind == LightKind::Directional);
    VOXEL_CHECK(frame.lights[1].kind == LightKind::Point);
    VOXEL_CHECK(frame.lights[2].kind == LightKind::Spot);
    VOXEL_CHECK(frame.lights[0].lights_scene && frame.lights[0].in_sky);
    VOXEL_CHECK(approx(frame.lights[2].spot_angle_degrees, 0.5F));

    point.set_enabled(false);
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(frame.lights.size() == 2);
    sun.set_sky_mode(SkyMode::SkyOnly);
    frame = build_render_frame(scene, Extent{8, 8});
    VOXEL_CHECK(!frame.lights[0].lights_scene && frame.lights[0].in_sky);

    scene.destroy_point_light(point_handle);
    VOXEL_CHECK(!scene.has_point_light(point_handle));
    VOXEL_CHECK(scene.point_lights().empty());
    VOXEL_CHECK(throws<std::out_of_range>([&scene, point_handle] {
        static_cast<void>(scene.point_light(point_handle));
    }));
    const PointLightHandle reused = scene.create_point_light();
    VOXEL_CHECK(reused.index == point_handle.index);
    VOXEL_CHECK(reused.generation != point_handle.generation);

    scene.destroy_directional_light(sun_handle);
    VOXEL_CHECK(!scene.has_directional_light(sun_handle));
    scene.destroy_spot_light(spot_handle);
    VOXEL_CHECK(!scene.has_spot_light(spot_handle));

    const SpotLightHandle kept = scene.create_spot_light();
    scene.spot_light(kept).set_energy(2.5F);
    Scene moved = std::move(scene);
    VOXEL_CHECK(approx(moved.spot_light(kept).energy(), 2.5F));
}

} // namespace voxel::test
