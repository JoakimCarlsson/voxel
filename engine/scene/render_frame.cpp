#include "scene/render_frame.hpp"

#include "renderer/atmosphere.hpp"
#include "renderer/depth_correction.hpp"
#include "vfx/particle_field.hpp"

#include <algorithm>
#include <cmath>
#include <span>

namespace voxel {

namespace {

/**
 * @brief Computes width over height, or one for an empty extent.
 * @param extent Target size.
 */
[[nodiscard]] float aspect_ratio(Extent extent) noexcept {
    if (extent.width == 0 || extent.height == 0) {
        return 1.0F;
    }
    return static_cast<float>(extent.width) / static_cast<float>(extent.height);
}

/**
 * @brief Converts a scene camera to its render description.
 * @param camera Camera to convert.
 * @param aspect Width divided by height of the target.
 * @return Camera pose, near plane and Vulkan-corrected view projection.
 */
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

/**
 * @brief Fills the render light fields shared by every light kind.
 * @param light Light to read.
 * @param kind Kind to assign.
 * @return Render light with kind-specific fields left at their defaults.
 */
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

/**
 * @brief Appends a directional light, with sky and scene lighting set from its
 * sky mode.
 * @param lights Render lights to append to.
 * @param light Light to convert.
 */
void append_directional(std::vector<RenderLight>& lights,
                        const DirectionalLight& light) {
    RenderLight result = common_light(light, LightKind::Directional);
    result.source_radius = std::tan(radians(light.angular_size()) * 0.5F);
    result.lights_scene = light.sky_mode() != SkyMode::SkyOnly;
    result.in_sky = light.sky_mode() != SkyMode::LightOnly;
    result.casts_cloud_shadow = light.cloud_shadow_enabled();
    lights.push_back(result);
}

/**
 * @brief Appends a point light.
 * @param lights Render lights to append to.
 * @param light Light to convert.
 */
void append_point(std::vector<RenderLight>& lights, const PointLight& light) {
    RenderLight result = common_light(light, LightKind::Point);
    result.range = light.range();
    result.source_radius = light.size();
    lights.push_back(result);
}

/**
 * @brief Appends a spot light.
 * @param lights Render lights to append to.
 * @param light Light to convert.
 */
void append_spot(std::vector<RenderLight>& lights, const SpotLight& light) {
    RenderLight result = common_light(light, LightKind::Spot);
    result.range = light.range();
    result.source_radius = light.size();
    result.spot_angle_degrees = light.angle();
    result.spot_angle_blend = light.angle_blend();
    lights.push_back(result);
}

[[nodiscard]] RenderParticleStyle
/**
 * @brief Converts particle draw settings to a render style.
 * @param draw Draw settings of an effect.
 * @return Render style with the same values.
 */
make_particle_style(const ParticleDraw& draw) noexcept {
    RenderParticleStyle style{};
    style.sprite = draw.sprite;
    style.billboard = draw.billboard;
    style.shading = draw.shading;
    style.blend = draw.blend;
    style.layer = draw.layer;
    style.size = draw.size;
    style.energy = draw.energy;
    style.emission = draw.emission;
    style.velocity_stretch = draw.velocity_stretch;
    style.soft_distance = draw.soft_distance;
    style.density = draw.density;
    style.ambient_share = draw.ambient_share;
    style.scatter_anisotropy = draw.scatter_anisotropy;
    style.scatter_floor = draw.scatter_floor;
    style.self_shadow = draw.self_shadow;
    style.receive_shadows = draw.receive_shadows;
    style.cast_shadows = draw.cast_shadows;
    return style;
}

/** Space that particles are simulated in, with the scale applied to their
 * sizes. */
struct ParticleSpace {
    Transform transform{};
    float size_scale{1.0F};
    bool local{};
};

/**
 * @brief Appends the active, visible particles to the frame, transformed out of
 * local space if required.
 * @param frame Frame to append to.
 * @param particles Particles to convert.
 * @param style Index of the style in the frame's style list.
 * @param space Space the particles are simulated in.
 */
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

/**
 * @brief Computes the brightness factor of a flickering particle light.
 * @param light Light settings.
 * @param seconds Emitter time in seconds.
 * @return Factor in [1 - flicker, 1]; one when the light does not flicker.
 */
[[nodiscard]] float flicker_of(const ParticleLight& light,
                               float seconds) noexcept {
    const float amount = light.flicker;
    if (amount <= 0.0F) {
        return 1.0F;
    }
    const float wave = (std::sin(seconds * 17.3F) * 0.5F) +
                       (std::sin((seconds * 7.1F) + 1.3F) * 0.3F) +
                       (std::sin((seconds * 29.7F) + 2.1F) * 0.2F);
    return 1.0F - (amount * (0.5F + (0.5F * wave)));
}

/**
 * @brief Appends a point light at the alpha-weighted centre of an emitter's
 * particles. Nothing is appended when no particle is visible.
 * @param frame Frame to append to.
 * @param effect Effect that defines the light.
 * @param emitter Emitter whose particles place and scale the light.
 * @param space Space the particles are simulated in.
 */
void append_particle_light(RenderFrame& frame,
                           const ParticleEffectAsset& effect,
                           const ParticleEmitter& emitter,
                           const ParticleSpace& space) {
    const ParticleLight& light = effect.light;
    float weight = 0.0F;
    Vec3 centre{};
    for (const Particle& particle : emitter.particles()) {
        if (particle.active && particle.color.alpha > 0.0F) {
            weight += particle.color.alpha;
            centre = centre + (particle.position * particle.color.alpha);
        }
    }
    if (weight <= 0.0F) {
        return;
    }
    centre = centre / weight;
    const float strength = std::min(
        2.0F * weight / static_cast<float>(std::max(effect.amount, 1U)), 1.0F);
    RenderLight out{};
    out.kind = LightKind::Point;
    out.position =
        space.local ? transform_point(space.transform, centre) : centre;
    out.color = light.color;
    out.energy = light.energy * strength * flicker_of(light, emitter.elapsed());
    out.range = light.range;
    out.source_radius = light.size;
    out.shadow = light.shadow;
    out.lights_scene = true;
    out.in_sky = false;
    frame.lights.push_back(out);
}

/**
 * @brief Multiplies two colors per channel.
 * @param a First color.
 * @param b Second color.
 */
[[nodiscard]] Color multiply(Color a, Color b) noexcept {
    return Color{a.r * b.r, a.g * b.g, a.b * b.b};
}

/**
 * @brief Samples the initial color ramp of an effect into the field palette.
 * @param effect Effect that holds the ramp.
 * @param out Field that receives the palette.
 */
void bake_palette(const ParticleEffectAsset& effect, RenderParticleField& out) {
    for (std::size_t sample = 0; sample < particle_field_ramp_samples;
         ++sample) {
        ParticleColor color{Color{}, 1.0F};
        if (!effect.color_initial_ramp.empty()) {
            const float offset =
                static_cast<float>(sample) /
                static_cast<float>(particle_field_ramp_samples - 1);
            color = sample_particle_gradient(effect.color_initial_ramp, offset);
        }
        out.palette[sample] = color.color;
        out.palette_alpha[sample] = color.alpha;
    }
}

/**
 * @brief Bakes the color, alpha and scale over life of a sub effect into an
 * impact description.
 * @param sub Effect spawned on impact.
 * @param out Impact that receives the baked curves.
 */
void bake_impact(const ParticleEffectAsset& sub, RenderParticleImpact& out) {
    out.style = make_particle_style(sub.draw);
    out.lifetime = std::max(sub.lifetime, 0.01F);
    out.size = sub.draw.size;
    const ParticleParameter& scale = sub.parameter(ParticleParameterId::Scale);
    out.scale_minimum = scale.minimum;
    out.scale_maximum = scale.maximum;
    for (std::size_t sample = 0; sample < particle_impact_samples; ++sample) {
        const float offset = static_cast<float>(sample) /
                             static_cast<float>(particle_impact_samples - 1);
        ParticleColor color{sub.color, 1.0F};
        if (!sub.color_ramp.empty()) {
            const ParticleColor ramp =
                sample_particle_gradient(sub.color_ramp, offset);
            color.color = multiply(color.color, ramp.color);
            color.alpha *= ramp.alpha;
        }
        color.alpha *= sample_particle_curve(sub.alpha_curve, offset);
        out.color[sample] = color.color;
        out.alpha[sample] = std::clamp(color.alpha, 0.0F, 1.0F);
        out.scale[sample] = sample_particle_curve(scale.curve, offset);
    }
}

/**
 * @brief Appends a field particle effect when its emitter emits and the field
 * has particles.
 * @param frame Frame to append to.
 * @param world World that owns the effects.
 * @param emitter Emitter of the field.
 * @param effect Effect with field settings.
 */
void append_field(RenderFrame& frame, const ParticleWorld& world,
                  const ParticleEmitter& emitter,
                  const ParticleEffectAsset& effect) {
    if (!emitter.emitting()) {
        return;
    }
    const std::uint32_t count =
        particle_field_count(effect.field, emitter.amount_ratio());
    if (count == 0) {
        return;
    }
    RenderParticleField out{};
    out.field = effect.field;
    out.style = make_particle_style(effect.draw);
    out.center = emitter.transform().origin;
    out.wind = world.wind() * effect.wind_influence;
    out.color = multiply(effect.color, emitter.tint());
    out.seed = emitter.seed();
    out.count = count;
    out.state = emitter.field_state();
    bake_palette(effect, out);
    const ParticleEffectHandle sub = world.sub_effect(emitter.effect());
    if (effect.sub_emitter.mode == ParticleSubEmitterMode::AtCollision &&
        effect.field.cover == ParticleFieldCover::Stop &&
        world.has_effect(sub)) {
        out.impact.count = particle_impact_count(effect.field, count);
        bake_impact(world.effect(sub), out.impact);
    }
    frame.particle_fields.push_back(out);
}

/**
 * @brief Appends the particles, styles and light of one emitter, or its field.
 * @param frame Frame to append to.
 * @param world World that owns the effects.
 * @param emitter Emitter to convert.
 */
void append_emitter(RenderFrame& frame, const ParticleWorld& world,
                    const ParticleEmitter& emitter) {
    if (!world.has_effect(emitter.effect())) {
        return;
    }
    const ParticleEffectAsset& effect = world.effect(emitter.effect());
    if (effect.field.enabled) {
        append_field(frame, world, emitter, effect);
        return;
    }
    if (emitter.alive() == 0) {
        return;
    }
    const Transform& transform = emitter.transform();
    const Vec3 scale = basis_scale(transform.basis);
    ParticleSpace space{transform, (scale.x + scale.y + scale.z) / 3.0F,
                        effect.local_coords};
    const auto style = static_cast<std::uint32_t>(frame.particle_styles.size());
    frame.particle_styles.push_back(make_particle_style(effect.draw));
    append_particles(frame, emitter.particles(), style, space);
    if (effect.light.enabled) {
        append_particle_light(frame, effect, emitter, space);
    }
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
/**
 * @brief Copies the environment settings into their render description.
 * @param environment Scene environment.
 */
make_render_environment(const Environment& environment) noexcept {
    RenderEnvironment result{};
    result.background_mode = environment.background_mode();
    result.background = environment.background_color();
    result.ambient = environment.ambient_color();
    result.ambient_energy = environment.ambient_energy();
    result.ambient_source = environment.ambient_source();
    result.sky_model = environment.sky_model();
    result.sky_top = environment.sky_top_color();
    result.sky_horizon = environment.sky_horizon_color();
    result.sky_ground = environment.sky_ground_color();
    result.sky_energy = environment.sky_energy();
    result.sky_haze = environment.sky_haze();
    result.star_energy = environment.star_energy();
    result.star_axis = environment.star_axis();
    result.star_rotation = environment.star_rotation();
    result.ao_enabled = environment.ambient_occlusion_enabled();
    result.ao_distance = environment.ambient_occlusion_distance();
    result.ao_intensity = environment.ambient_occlusion_intensity();
    result.soft_shadows_enabled = environment.soft_shadows_enabled();
    result.shadow_softness = environment.shadow_softness();
    result.taa_enabled = environment.taa_enabled();
    result.taa_history_weight = environment.taa_history_weight();
    result.bloom_enabled = environment.bloom_enabled();
    result.bloom_threshold = environment.bloom_threshold();
    result.bloom_intensity = environment.bloom_intensity();
    result.exposure = environment.exposure();
    result.exposure_mode = environment.exposure_mode();
    result.auto_exposure = environment.auto_exposure();
    result.tonemapper = environment.tonemapper();
    result.fog = environment.fog();
    result.clouds = environment.clouds();
    result.atmosphere = environment.atmosphere();
    result.cloud_weather_map = environment.cloud_weather_map();
    return result;
}

/**
 * @brief Attenuates sky directional lights by atmospheric transmittance and
 * stops those fully blocked from lighting the scene. Does nothing unless the
 * sky model is physical.
 * @param frame Frame whose lights are updated.
 */
void apply_atmosphere(RenderFrame& frame) noexcept {
    if (frame.environment.sky_model != SkyModel::Physical) {
        return;
    }
    const AtmosphereParameters atmosphere = make_atmosphere_parameters(frame);
    for (RenderLight& light : frame.lights) {
        if (light.kind != LightKind::Directional || !light.in_sky) {
            continue;
        }
        light.transmittance =
            sun_transmittance(atmosphere, make_sky_light(light));
        if (std::max({light.transmittance.x, light.transmittance.y,
                      light.transmittance.z}) <= 0.0F) {
            light.lights_scene = false;
        }
    }
}

/**
 * @brief Marks the brightest sky directional light that casts cloud shadows as
 * the cloud shadow light. Does nothing when clouds or their shadows are
 * disabled.
 * @param frame Frame whose lights are updated.
 */
void choose_cloud_shadow_light(RenderFrame& frame) noexcept {
    if (!frame.environment.clouds.enabled ||
        frame.environment.clouds.shadow <= 0.0F) {
        return;
    }
    RenderLight* brightest = nullptr;
    float brightest_luminance = 0.0F;
    for (RenderLight& light : frame.lights) {
        if (light.kind != LightKind::Directional || !light.in_sky ||
            !light.lights_scene || !light.casts_cloud_shadow) {
            continue;
        }
        const float luminance =
            light.energy * (light.color.r * light.transmittance.x +
                            light.color.g * light.transmittance.y +
                            light.color.b * light.transmittance.z);
        if (luminance > brightest_luminance) {
            brightest = &light;
            brightest_luminance = luminance;
        }
    }
    if (brightest != nullptr) {
        brightest->cloud_shadow = true;
    }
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
    frame.weather = scene.weather();
    apply_atmosphere(frame);
    choose_cloud_shadow_light(frame);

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
        const EntityHandle owner = scene.particle_emitter_entity(handle);
        if (!emitter.enabled() || emitter.suspended() ||
            (owner.valid() && !scene.is_entity_active_in_hierarchy(owner))) {
            continue;
        }
        append_emitter(frame, particles, emitter);
    }
    return frame;
}

} // namespace voxel
