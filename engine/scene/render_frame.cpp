#include "scene/render_frame.hpp"

#include "physics/physics_debug.hpp"
#include "renderer/depth_correction.hpp"

#include <cmath>
#include <span>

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

[[nodiscard]] RenderLight common_light(const Light& light,
                                       LightKind kind) noexcept {
    RenderLight result{};
    result.kind = kind;
    result.position = light.position();
    result.direction = light.direction();
    result.color = light.color();
    result.energy = light.energy();
    result.shadow = light.shadow_enabled();
    result.lights_scene = true;
    result.in_sky = false;
    return result;
}

void append_directional(std::vector<RenderLight>& lights,
                        const DirectionalLight& light) {
    RenderLight result = common_light(light, LightKind::Directional);
    result.source_radius = std::tan(radians(light.angular_size()) * 0.5F);
    result.lights_scene = light.sky_mode() != SkyMode::SkyOnly;
    result.in_sky = light.sky_mode() != SkyMode::LightOnly;
    lights.push_back(result);
}

void append_point(std::vector<RenderLight>& lights, const PointLight& light) {
    RenderLight result = common_light(light, LightKind::Point);
    result.range = light.range();
    result.source_radius = light.size();
    lights.push_back(result);
}

void append_spot(std::vector<RenderLight>& lights, const SpotLight& light) {
    RenderLight result = common_light(light, LightKind::Spot);
    result.range = light.range();
    result.source_radius = light.size();
    result.spot_angle_degrees = light.angle();
    result.spot_angle_blend = light.angle_blend();
    lights.push_back(result);
}

[[nodiscard]] RenderEnvironment
make_render_environment(const Environment& environment) noexcept {
    RenderEnvironment result{};
    result.background_mode = environment.background_mode();
    result.background = environment.background_color();
    result.ambient = environment.ambient_color();
    result.ambient_energy = environment.ambient_energy();
    result.ambient_source = environment.ambient_source();
    result.sky_top = environment.sky_top_color();
    result.sky_horizon = environment.sky_horizon_color();
    result.sky_ground = environment.sky_ground_color();
    result.sky_energy = environment.sky_energy();
    result.ao_enabled = environment.ambient_occlusion_enabled();
    result.ao_distance = environment.ambient_occlusion_distance();
    result.ao_intensity = environment.ambient_occlusion_intensity();
    result.exposure = environment.exposure();
    result.tonemapper = environment.tonemapper();
    return result;
}

} // namespace

RenderFrame build_render_frame(const Scene& scene, Extent extent) {
    RenderFrame frame{};
    frame.extent = extent;

    if (const Camera* camera = scene.find_current_camera()) {
        frame.camera = make_render_camera(*camera, aspect_ratio(extent));
    }

    for (const DirectionalLightHandle handle : scene.directional_lights()) {
        const DirectionalLight& light = scene.directional_light(handle);
        if (light.enabled() && scene.is_entity_active_in_hierarchy(
                                   scene.directional_light_entity(handle))) {
            append_directional(frame.lights, light);
        }
    }
    for (const PointLightHandle handle : scene.point_lights()) {
        const PointLight& light = scene.point_light(handle);
        if (light.enabled() && scene.is_entity_active_in_hierarchy(
                                   scene.point_light_entity(handle))) {
            append_point(frame.lights, light);
        }
    }
    for (const SpotLightHandle handle : scene.spot_lights()) {
        const SpotLight& light = scene.spot_light(handle);
        if (light.enabled() && scene.is_entity_active_in_hierarchy(
                                   scene.spot_light_entity(handle))) {
            append_spot(frame.lights, light);
        }
    }

    frame.environment = make_render_environment(scene.environment());

    const WorldVolume& volume = scene.world_volume();
    frame.world_volume =
        RenderWorldVolume{volume.enabled(), volume.origin(), volume.dims()};

    frame.grids.reserve(scene.voxel_grids().size());
    for (const VoxelGridHandle handle : scene.voxel_grids()) {
        if (!scene.is_entity_active_in_hierarchy(
                scene.voxel_grid_entity(handle))) {
            continue;
        }
        frame.grids.push_back(RenderGrid{handle, &scene.voxel_grid(handle)});
    }

    DebugLines lines;
    build_physics_debug_lines(scene.physics(), lines);
    const std::span<const DebugVertex> vertices = lines.vertices();
    frame.debug_vertices.assign(vertices.begin(), vertices.end());
    return frame;
}

} // namespace voxel
