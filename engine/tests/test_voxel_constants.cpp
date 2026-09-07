#include "renderer/depth_correction.hpp"
#include "renderer/lighting_math.hpp"
#include "renderer/voxel_constants.hpp"
#include "scene/render_frame.hpp"
#include "tests/check.hpp"

#include <cmath>
#include <numbers>
#include <voxel/scene.hpp>

namespace voxel::test {

void test_voxel_constants() {
    const Mat4 correction = vulkan_depth_correction();
    VOXEL_CHECK(approx(transform_point(correction, Vec3{0.5F, 0.5F, -1.0F}),
                       Vec3{0.5F, -0.5F, 1.0F}));
    VOXEL_CHECK(approx(transform_point(correction, Vec3{0.0F, 0.0F, 1.0F}),
                       Vec3{0.0F, 0.0F, 0.0F}));

    const SpotCone cone = make_spot_cone(30.0F, 0.5F);
    VOXEL_CHECK(approx(spot_cone(std::cos(radians(15.0F)), cone), 1.0F));
    VOXEL_CHECK(approx(spot_cone(std::cos(radians(30.0F)), cone), 0.0F));
    const float mid = spot_cone(std::cos(radians(22.5F)), cone);
    VOXEL_CHECK(mid > 0.0F && mid < 1.0F);
    VOXEL_CHECK(approx(spot_cone(1.0F, SpotCone{}), 1.0F));

    const float inv_r2 = 1.0F / (4.0F * 4.0F);
    VOXEL_CHECK(std::isfinite(windowed_inverse_square(0.0F, inv_r2)));
    VOXEL_CHECK(approx(windowed_inverse_square(16.0F, inv_r2), 0.0F));
    VOXEL_CHECK(windowed_inverse_square(1.0F, inv_r2) >
                windowed_inverse_square(4.0F, inv_r2));
    VOXEL_CHECK(windowed_inverse_square(4.0F, inv_r2) >
                windowed_inverse_square(9.0F, inv_r2));

    Scene scene;
    const Extent extent{1600, 800};
    FrameHistory history{};
    const RenderFrame empty = build_render_frame(scene, extent);
    VOXEL_CHECK(!empty.camera.has_value());
    const FrameUniforms no_camera = make_frame_uniforms(empty, history, 0);
    VOXEL_CHECK(approx(no_camera.view_projection.m[0], 1.0F));
    VOXEL_CHECK(no_camera.light_count == 0);
    VOXEL_CHECK(no_camera.ao_rays == ambient_occlusion_rays);
    VOXEL_CHECK(no_camera.tonemapper ==
                static_cast<std::uint32_t>(Tonemapper::Aces));
    VOXEL_CHECK(approx(no_camera.ambient, sky_ambient(empty.environment)));
    VOXEL_CHECK(no_camera.history_limit == default_history_limit);

    const CameraHandle camera_handle = scene.create_camera();
    Camera& camera = scene.camera(camera_handle);
    camera.set_perspective(90.0F, ClipRange{1.0F, 100.0F});
    camera.look_at_from(Vec3{0.0F, 0.0F, 5.0F}, Vec3{0.0F, 0.0F, 0.0F});
    scene.set_current_camera(camera_handle);
    scene.environment().set_ambient_source(AmbientSource::Color);
    scene.environment().set_ambient_color(Color{0.2F, 0.4F, 0.6F});
    scene.environment().set_ambient_energy(0.5F);
    scene.environment().set_ambient_occlusion_enabled(false);
    scene.environment().set_tonemapper(Tonemapper::Linear);
    const VoxelGridHandle grid_handle =
        scene.create_voxel_grid(GridDims{4, 2, 3}, Vec3{1.0F, 2.0F, 3.0F});
    const DirectionalLightHandle sun_handle = scene.create_directional_light();
    scene.directional_light(sun_handle).set_energy(2.0F);
    scene.directional_light(sun_handle).set_color(Color{1.0F, 0.5F, 0.25F});
    const SpotLightHandle spot_handle = scene.create_spot_light();
    scene.spot_light(spot_handle).set_range(2.0F);
    scene.spot_light(spot_handle).set_angle(30.0F);
    scene.spot_light(spot_handle).set_angle_blend(0.5F);
    scene.spot_light(spot_handle).set_shadow_enabled(false);

    const RenderFrame frame = build_render_frame(scene, extent);
    VOXEL_CHECK(frame.camera.has_value());
    VOXEL_CHECK(frame.grids.size() == 1);
    VOXEL_CHECK(frame.grids[0].handle == grid_handle);
    VOXEL_CHECK(frame.lights.size() == 2);
    if (!frame.camera.has_value()) {
        return;
    }

    const RenderCamera& render_camera = *frame.camera;
    VOXEL_CHECK(approx(render_camera.position, Vec3{0.0F, 0.0F, 5.0F}));
    VOXEL_CHECK(approx(render_camera.near_half_extents, Vec2{2.0F, 1.0F}));
    const Vec3 near_centre =
        transform_point(render_camera.view_projection, Vec3{0.0F, 0.0F, 4.0F});
    VOXEL_CHECK(approx(near_centre.z, 1.0F));
    const Vec3 up_right =
        transform_point(render_camera.view_projection, Vec3{2.0F, 1.0F, 4.0F});
    VOXEL_CHECK(approx(up_right.x, 1.0F));
    VOXEL_CHECK(approx(up_right.y, -1.0F));

    history.view_projection = render_camera.view_projection;
    history.camera_position = render_camera.position;
    history.frame_index = 7;
    history.history_limit = changed_history_limit;
    const FrameUniforms uniforms = make_frame_uniforms(frame, history, 1);
    VOXEL_CHECK(approx(uniforms.camera_position, Vec3{0.0F, 0.0F, 5.0F}));
    VOXEL_CHECK(approx(uniforms.prev_camera_position, Vec3{0.0F, 0.0F, 5.0F}));
    VOXEL_CHECK(approx(uniforms.prev_view_projection.m[5],
                       render_camera.view_projection.m[5]));
    VOXEL_CHECK(uniforms.frame_index == 7);
    VOXEL_CHECK(uniforms.history_limit == changed_history_limit);
    VOXEL_CHECK(uniforms.light_count == 2);
    VOXEL_CHECK(uniforms.grid_count == 1);
    VOXEL_CHECK(uniforms.extent[0] == 1600 && uniforms.extent[1] == 800);
    VOXEL_CHECK(uniforms.ao_rays == 0);
    VOXEL_CHECK(uniforms.tonemapper ==
                static_cast<std::uint32_t>(Tonemapper::Linear));
    VOXEL_CHECK(approx(uniforms.ambient, Vec3{0.1F, 0.2F, 0.3F}));
    VOXEL_CHECK(approx(uniforms.voxel_size, 0.1F));

    const GpuLight sun = make_gpu_light(frame.lights[0]);
    VOXEL_CHECK(sun.kind == static_cast<std::uint32_t>(LightKind::Directional));
    VOXEL_CHECK(approx(sun.radiance,
                       Vec3{2.0F, 1.0F, 0.5F} * std::numbers::pi_v<float>,
                       1e-3F));
    VOXEL_CHECK(approx(sun.source_radius, std::tan(radians(1.0F) * 0.5F)));
    VOXEL_CHECK((sun.flags & light_flag_shadow) != 0);
    VOXEL_CHECK((sun.flags & light_flag_in_sky) != 0);
    VOXEL_CHECK(approx(sun.spot_offset, 1.0F));

    const GpuLight spot = make_gpu_light(frame.lights[1]);
    VOXEL_CHECK(spot.kind == static_cast<std::uint32_t>(LightKind::Spot));
    VOXEL_CHECK(approx(spot.range, 2.0F));
    VOXEL_CHECK(approx(spot.inv_range_sq, 0.25F));
    VOXEL_CHECK((spot.flags & light_flag_shadow) == 0);
    VOXEL_CHECK(approx(spot_cone(std::cos(radians(15.0F)),
                                 SpotCone{spot.spot_scale, spot.spot_offset}),
                       1.0F));
    VOXEL_CHECK(approx(spot_cone(std::cos(radians(30.0F)),
                                 SpotCone{spot.spot_scale, spot.spot_offset}),
                       0.0F));

    VOXEL_CHECK(sizeof(GpuPaletteEntry) ==
                palette_entry_vec4s * sizeof(std::array<float, 4>));
    Material lamp = default_material(material_band_first(MaterialType::Glass));
    lamp.emissive = 3.0F;
    lamp.roughness = 0.0F;
    lamp.metallic = 2.0F;
    const GpuPaletteEntry entry = make_gpu_palette_entry(lamp);
    VOXEL_CHECK(approx(entry.emissive, 3.0F));
    VOXEL_CHECK(approx(entry.roughness, 0.02F));
    VOXEL_CHECK(approx(entry.metallic, 1.0F));
    VOXEL_CHECK(approx(entry.color.r, lamp.color.r));
}

} // namespace voxel::test
