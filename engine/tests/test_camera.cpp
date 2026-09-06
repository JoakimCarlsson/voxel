#include "tests/check.hpp"

#include <voxel/camera.hpp>

namespace voxel::test {

void test_camera() {
    Camera camera{};
    VOXEL_CHECK(camera.projection_mode() == ProjectionMode::Perspective);
    VOXEL_CHECK(approx(camera.fov_degrees(), 75.0F));
    VOXEL_CHECK(approx(camera.size(), 1.0F));
    VOXEL_CHECK(approx(camera.z_near(), 0.05F));
    VOXEL_CHECK(approx(camera.z_far(), 4000.0F));
    VOXEL_CHECK(camera.keep_aspect() == KeepAspect::Height);
    VOXEL_CHECK(approx(camera.forward(), Vec3{0.0F, 0.0F, -1.0F}));
    VOXEL_CHECK(approx(camera.right(), Vec3{1.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(camera.up(), Vec3{0.0F, 1.0F, 0.0F}));

    camera.set_fov_degrees(500.0F);
    VOXEL_CHECK(approx(camera.fov_degrees(), 179.0F));
    camera.set_fov_degrees(-3.0F);
    VOXEL_CHECK(approx(camera.fov_degrees(), 1.0F));
    camera.set_size(-1.0F);
    VOXEL_CHECK(camera.size() > 0.0F);
    camera.set_clip_range(ClipRange{5.0F, 1.0F});
    VOXEL_CHECK(camera.z_far() > camera.z_near());
    camera.set_z_near(-1.0F);
    VOXEL_CHECK(camera.z_near() > 0.0F);

    camera.set_perspective(90.0F, ClipRange{1.0F, 100.0F});
    camera.look_at_from(Vec3{0.0F, 0.0F, 5.0F}, Vec3{0.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(camera.position(), Vec3{0.0F, 0.0F, 5.0F}));
    VOXEL_CHECK(approx(camera.forward(), Vec3{0.0F, 0.0F, -1.0F}));
    VOXEL_CHECK(approx(camera.right(), Vec3{1.0F, 0.0F, 0.0F}));

    const Mat4 view = camera.view_matrix();
    VOXEL_CHECK(approx(transform_point(view, Vec3{0.0F, 0.0F, 0.0F}),
                       Vec3{0.0F, 0.0F, -5.0F}));
    VOXEL_CHECK(approx(transform_point(view, Vec3{1.0F, 2.0F, 5.0F}),
                       Vec3{1.0F, 2.0F, 0.0F}));

    const float aspect = 2.0F;
    const Projection projection = camera.projection(aspect);
    VOXEL_CHECK(approx(projection.fov_y_degrees(), 90.0F, 1e-3F));
    VOXEL_CHECK(approx(projection.aspect(), 2.0F));
    VOXEL_CHECK(approx(projection.viewport_half_extents(), Vec2{2.0F, 1.0F}));

    camera.set_keep_aspect(KeepAspect::Width);
    const Projection wide = camera.projection(aspect);
    VOXEL_CHECK(approx(wide.viewport_half_extents(), Vec2{1.0F, 0.5F}));
    camera.set_keep_aspect(KeepAspect::Height);

    const Vec3 centre = camera.project_ray_normal(Vec2{0.0F, 0.0F}, aspect);
    VOXEL_CHECK(approx(centre, Vec3{0.0F, 0.0F, -1.0F}));
    const Vec3 corner = camera.project_ray_normal(Vec2{1.0F, 1.0F}, aspect);
    VOXEL_CHECK(approx(corner, normalize(Vec3{2.0F, 1.0F, -1.0F})));
    VOXEL_CHECK(approx(camera.project_ray_origin(Vec2{1.0F, 1.0F}, aspect),
                       camera.position()));

    const std::optional<Vec2> ndc =
        camera.unproject_position(Vec3{2.0F, 1.0F, 4.0F}, aspect);
    VOXEL_CHECK(ndc.has_value());
    VOXEL_CHECK(ndc && approx(*ndc, Vec2{1.0F, 1.0F}));
    VOXEL_CHECK(!camera.unproject_position(camera.position(), aspect));

    VOXEL_CHECK(approx(camera.project_position(Vec2{1.0F, 1.0F}, aspect, 4.0F),
                       Vec3{8.0F, 4.0F, 1.0F}));
    VOXEL_CHECK(camera.is_position_behind(Vec3{0.0F, 0.0F, 6.0F}));
    VOXEL_CHECK(camera.is_position_behind(Vec3{0.0F, 0.0F, 4.5F}));
    VOXEL_CHECK(!camera.is_position_behind(Vec3{0.0F, 0.0F, 3.0F}));

    camera.set_v_offset(1.0F);
    VOXEL_CHECK(
        approx(camera.camera_transform().origin, Vec3{0.0F, 1.0F, 5.0F}));
    VOXEL_CHECK(approx(camera.position(), Vec3{0.0F, 0.0F, 5.0F}));
    camera.set_v_offset(0.0F);

    camera.set_orthographic(4.0F, ClipRange{1.0F, 100.0F});
    VOXEL_CHECK(camera.projection_mode() == ProjectionMode::Orthographic);
    VOXEL_CHECK(approx(camera.project_ray_normal(Vec2{1.0F, 1.0F}, aspect),
                       Vec3{0.0F, 0.0F, -1.0F}));
    VOXEL_CHECK(approx(camera.project_ray_origin(Vec2{1.0F, 1.0F}, aspect),
                       Vec3{4.0F, 2.0F, 4.0F}));
    VOXEL_CHECK(approx(camera.project_position(Vec2{1.0F, 1.0F}, aspect, 4.0F),
                       Vec3{4.0F, 2.0F, 1.0F}));

    Camera tilted{};
    tilted.look_at_from(Vec3{3.0F, 2.0F, 3.0F}, Vec3{0.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(tilted.forward(), normalize(Vec3{-3.0F, -2.0F, -3.0F})));
    VOXEL_CHECK(approx(tilted.right().y, 0.0F));
    VOXEL_CHECK(tilted.up().y > 0.0F);
    VOXEL_CHECK(approx(cross(tilted.right(), tilted.up()), -tilted.forward()));
    tilted.set_position(Vec3{1.0F, 1.0F, 1.0F});
    VOXEL_CHECK(approx(tilted.position(), Vec3{1.0F, 1.0F, 1.0F}));
    VOXEL_CHECK(approx(tilted.forward(), normalize(Vec3{-3.0F, -2.0F, -3.0F})));
}

} // namespace voxel::test
