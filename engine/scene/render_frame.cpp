#include "scene/render_frame.hpp"

#include "renderer/depth_correction.hpp"

namespace voxel {

namespace {

[[nodiscard]] float aspect_ratio(Extent extent) noexcept {
    if (extent.width == 0 || extent.height == 0) {
        return 1.0F;
    }
    return static_cast<float>(extent.width) / static_cast<float>(extent.height);
}

[[nodiscard]] RenderCamera make_render_camera(const Camera& camera,
                                              float aspect) noexcept {
    const Transform transform = camera.camera_transform();
    const Projection projection = camera.projection(aspect);
    RenderCamera result{};
    result.position = transform.origin;
    result.right = transform.basis.x;
    result.up = transform.basis.y;
    result.forward = -transform.basis.z;
    result.near_half_extents = projection.viewport_half_extents();
    result.z_near = projection.z_near();
    result.view_projection =
        vulkan_depth_correction() * projection.matrix() * camera.view_matrix();
    result.orthographic =
        camera.projection_mode() == ProjectionMode::Orthographic;
    return result;
}

} // namespace

RenderFrame build_render_frame(const Scene& scene, Extent extent) {
    RenderFrame frame{};
    frame.extent = extent;

    if (const Camera* camera = scene.find_current_camera()) {
        frame.camera = make_render_camera(*camera, aspect_ratio(extent));
    }

    const DirectionalLight& sun = scene.sun();
    frame.sun =
        RenderLight{sun.direction(), sun.color(), sun.energy(), sun.enabled()};

    const Environment& environment = scene.environment();
    frame.environment = RenderEnvironment{environment.background_color(),
                                          environment.ambient_color(),
                                          environment.ambient_energy()};

    for (const VoxelGridHandle handle : scene.voxel_grids()) {
        frame.grids.push_back(RenderGrid{handle, &scene.voxel_grid(handle)});
    }
    return frame;
}

} // namespace voxel
