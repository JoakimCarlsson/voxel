#include "renderer/depth_correction.hpp"
#include "renderer/voxel_constants.hpp"
#include "scene/render_frame.hpp"
#include "tests/check.hpp"

#include <voxel/scene.hpp>

namespace voxel::test {

void test_voxel_constants() {
    const Mat4 correction = vulkan_depth_correction();
    VOXEL_CHECK(approx(transform_point(correction, Vec3{0.5F, 0.5F, -1.0F}),
                       Vec3{0.5F, -0.5F, 1.0F}));
    VOXEL_CHECK(approx(transform_point(correction, Vec3{0.0F, 0.0F, 1.0F}),
                       Vec3{0.0F, 0.0F, 0.0F}));

    Scene scene;
    const Extent extent{1600, 800};
    RenderFrame empty = build_render_frame(scene, extent);
    VOXEL_CHECK(!empty.camera.has_value());
    VOXEL_CHECK(empty.grids.empty());
    const FrameUniforms no_camera = make_frame_uniforms(empty);
    VOXEL_CHECK(approx(no_camera.view_projection.m[0], 1.0F));
    VOXEL_CHECK(approx(no_camera.sun_energy, 1.0F));
    VOXEL_CHECK(approx(no_camera.ambient_color.x, 0.35F));

    const CameraHandle camera_handle = scene.create_camera();
    Camera& camera = scene.camera(camera_handle);
    camera.set_perspective(90.0F, ClipRange{1.0F, 100.0F});
    camera.look_at_from(Vec3{0.0F, 0.0F, 5.0F}, Vec3{0.0F, 0.0F, 0.0F});
    scene.set_current_camera(camera_handle);
    scene.sun().set_enabled(false);
    const VoxelGridHandle grid_handle =
        scene.create_voxel_grid(GridDims{4, 2, 3}, Vec3{1.0F, 2.0F, 3.0F});

    const RenderFrame frame = build_render_frame(scene, extent);
    VOXEL_CHECK(frame.camera.has_value());
    VOXEL_CHECK(frame.grids.size() == 1);
    VOXEL_CHECK(frame.grids[0].handle == grid_handle);
    VOXEL_CHECK(frame.grids[0].grid == &scene.voxel_grid(grid_handle));
    if (!frame.camera.has_value()) {
        return;
    }

    const RenderCamera& render_camera = *frame.camera;
    VOXEL_CHECK(approx(render_camera.position, Vec3{0.0F, 0.0F, 5.0F}));
    VOXEL_CHECK(approx(render_camera.forward, Vec3{0.0F, 0.0F, -1.0F}));
    VOXEL_CHECK(approx(render_camera.near_half_extents, Vec2{2.0F, 1.0F}));
    VOXEL_CHECK(approx(render_camera.z_near, 1.0F));
    VOXEL_CHECK(!render_camera.orthographic);

    const Vec3 near_centre =
        transform_point(render_camera.view_projection, Vec3{0.0F, 0.0F, 4.0F});
    VOXEL_CHECK(approx(near_centre.z, 1.0F));
    const Vec3 far_centre = transform_point(render_camera.view_projection,
                                            Vec3{0.0F, 0.0F, -95.0F});
    VOXEL_CHECK(approx(far_centre.z, 0.0F, 1e-3F));
    const Vec3 up_right =
        transform_point(render_camera.view_projection, Vec3{2.0F, 1.0F, 4.0F});
    VOXEL_CHECK(approx(up_right.x, 1.0F));
    VOXEL_CHECK(approx(up_right.y, -1.0F));

    const Vec2 ndc{0.5F, -0.25F};
    const Vec3 reconstructed = normalize(
        render_camera.forward * render_camera.z_near +
        render_camera.right * (ndc.x * render_camera.near_half_extents.x) +
        render_camera.up * (ndc.y * render_camera.near_half_extents.y));
    VOXEL_CHECK(approx(reconstructed, camera.project_ray_normal(ndc, 2.0F)));

    const FrameUniforms uniforms = make_frame_uniforms(frame);
    VOXEL_CHECK(approx(uniforms.camera_position, Vec3{0.0F, 0.0F, 5.0F}));
    VOXEL_CHECK(approx(uniforms.near_half_width, 2.0F));
    VOXEL_CHECK(approx(uniforms.near_half_height, 1.0F));
    VOXEL_CHECK(uniforms.orthographic == 0);
    VOXEL_CHECK(approx(uniforms.sun_energy, 0.0F));
    VOXEL_CHECK(approx(uniforms.sun_direction, scene.sun().direction()));
    VOXEL_CHECK(approx(uniforms.view_projection.m[5],
                       render_camera.view_projection.m[5]));

    const GridPushConstants constants =
        make_grid_push_constants(scene.voxel_grid(grid_handle));
    VOXEL_CHECK(approx(constants.grid_origin, Vec3{1.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(approx(constants.voxel_size, 0.1F));
    VOXEL_CHECK(constants.grid_dims[0] == 4 && constants.grid_dims[1] == 2 &&
                constants.grid_dims[2] == 3);
}

} // namespace voxel::test
