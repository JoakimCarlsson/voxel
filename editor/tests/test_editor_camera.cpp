#include "preview/editor_camera.hpp"
#include "tests/check.hpp"

#include <cmath>

namespace voxel::editor::test {

void test_editor_camera() {
    EditorCamera camera;
    const float start_distance = camera.distance();
    VOXEL_CHECK(start_distance > 0.0F);
    VOXEL_CHECK(
        approx(length(camera.position() - camera.target()), start_distance));

    CameraInput zoom_in{};
    zoom_in.wheel = 1.0F;
    camera.update(zoom_in);
    VOXEL_CHECK(camera.distance() < start_distance);

    CameraInput zoom_out{};
    zoom_out.wheel = -1.0F;
    camera.update(zoom_out);
    VOXEL_CHECK(approx(camera.distance(), start_distance, 1e-3F));

    CameraInput orbit{};
    orbit.orbit = true;
    orbit.pointer_delta = Vec2{0.0F, 100000.0F};
    camera.update(orbit);
    VOXEL_CHECK(
        approx(length(camera.position() - camera.target()), camera.distance()));
    VOXEL_CHECK(std::isfinite(camera.position().y));

    const Vec3 eye_before_look = camera.position();
    const Vec3 target_before_look = camera.target();
    CameraInput look{};
    look.look = true;
    look.pointer_delta = Vec2{40.0F, 15.0F};
    camera.update(look);
    VOXEL_CHECK(approx(camera.position(), eye_before_look, 1e-3F));
    VOXEL_CHECK(!approx(camera.target(), target_before_look));
    VOXEL_CHECK(
        approx(length(camera.position() - camera.target()), camera.distance()));

    CameraInput zoom_drag{};
    zoom_drag.zoom_drag = true;
    zoom_drag.pointer_delta = Vec2{0.0F, 80.0F};
    const float distance_before_zoom_drag = camera.distance();
    camera.update(zoom_drag);
    VOXEL_CHECK(camera.distance() > distance_before_zoom_drag);

    CameraInput fly_wheel{};
    fly_wheel.fly = true;
    fly_wheel.wheel = 1.0F;
    const float distance_before_fly = camera.distance();
    const float speed_before_fly = camera.fly_speed();
    camera.update(fly_wheel);
    VOXEL_CHECK(approx(camera.distance(), distance_before_fly));
    VOXEL_CHECK(camera.fly_speed() > speed_before_fly);

    const Vec3 before_pan = camera.target();
    CameraInput pan{};
    pan.pan = true;
    pan.pointer_delta = Vec2{50.0F, 0.0F};
    camera.update(pan);
    VOXEL_CHECK(!approx(camera.target(), before_pan));

    camera.reset();
    VOXEL_CHECK(approx(camera.distance(), start_distance));

    camera.frame(Aabb{Vec3{-1.0F, -1.0F, -1.0F}, Vec3{1.0F, 1.0F, 1.0F}});
    VOXEL_CHECK(approx(camera.target(), Vec3{}));
    VOXEL_CHECK(camera.distance() > 1.0F);

    camera.frame(Aabb{Vec3{5.0F, 5.0F, 5.0F}, Vec3{5.0F, 5.0F, 5.0F}});
    VOXEL_CHECK(approx(camera.target(), Vec3{5.0F, 5.0F, 5.0F}));
    VOXEL_CHECK(camera.distance() > 0.0F);

    camera.set_fov_degrees(1000.0F);
    VOXEL_CHECK(camera.fov_degrees() <= 110.0F);
    camera.set_fov_degrees(0.0F);
    VOXEL_CHECK(camera.fov_degrees() >= 20.0F);
}

} // namespace voxel::editor::test
