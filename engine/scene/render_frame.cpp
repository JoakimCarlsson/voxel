#include "scene/render_frame.hpp"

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

[[nodiscard]] RenderParticleStyle
make_particle_style(const ParticleDraw& draw) noexcept {
    RenderParticleStyle style{};
    style.sprite = draw.sprite;
    style.billboard = draw.billboard;
    style.shading = draw.shading;
    style.blend = draw.blend;
    style.energy = draw.energy;
    style.emission = draw.emission;
    style.velocity_stretch = draw.velocity_stretch;
    style.soft_distance = draw.soft_distance;
    style.density = draw.density;
    style.self_shadow = draw.self_shadow;
    style.receive_shadows = draw.receive_shadows;
    return style;
}

struct ParticleSpace {
    Transform transform{};
    float size_scale{1.0F};
    bool local{};
};

void append_particles(RenderFrame& frame, std::span<const Particle> particles,
                      std::uint32_t style, const ParticleSpace& space) {
    for (const Particle& particle : particles) {
        if (!particle.active || particle.color.alpha <= 0.0F ||
            particle.size <= 0.0F) {
            continue;
        }
        RenderParticle out{};
        out.position = space.local
                           ? transform_point(space.transform, particle.position)
                           : particle.position;
        out.velocity = space.local ? space.transform.basis * particle.velocity
                                   : particle.velocity;
        out.size = particle.size * space.size_scale;
        out.angle = particle.angle;
        out.color = particle.color.color;
        out.alpha = particle.color.alpha;
        out.style = style;
        out.seed = particle.seed;
        out.age =
            particle.lifetime > 0.0F ? particle.age / particle.lifetime : 0.0F;
        frame.particles.push_back(out);
    }
}

void append_emitter(RenderFrame& frame, const ParticleWorld& world,
                    const ParticleEmitter& emitter) {
    if (!world.has_effect(emitter.effect()) || emitter.alive() == 0) {
        return;
    }
    const ParticleEffectAsset& effect = world.effect(emitter.effect());
    const Transform& transform = emitter.transform();
    const Vec3 scale = basis_scale(transform.basis);
    ParticleSpace space{transform, (scale.x + scale.y + scale.z) / 3.0F,
                        effect.local_coords};
    const auto style = static_cast<std::uint32_t>(frame.particle_styles.size());
    frame.particle_styles.push_back(make_particle_style(effect.draw));
    append_particles(frame, emitter.particles(), style, space);
    const ParticleEffectHandle sub = world.sub_effect(emitter.effect());
    if (!emitter.sub_particles().empty() && world.has_effect(sub)) {
        const auto sub_style =
            static_cast<std::uint32_t>(frame.particle_styles.size());
        frame.particle_styles.push_back(
            make_particle_style(world.effect(sub).draw));
        append_particles(frame, emitter.sub_particles(), sub_style,
                         ParticleSpace{});
    }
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

    const ParticleWorld& particles = scene.particles();
    for (const ParticleEmitterHandle handle : scene.particle_emitters()) {
        const ParticleEmitter& emitter = particles.emitter(handle);
        if (!emitter.enabled() || emitter.suspended() ||
            !scene.is_entity_active_in_hierarchy(
                scene.particle_emitter_entity(handle))) {
            continue;
        }
        append_emitter(frame, particles, emitter);
    }
    return frame;
}

} // namespace voxel
