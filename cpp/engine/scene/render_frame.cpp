#include "scene/render_frame.hpp"

#include "scene/frame_bridge.hpp"
#include "scene/scene_internal.hpp"

#include <cstdint>
#include <span>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <vector>

namespace voxel {

namespace {

/**
 * @brief Converts a flag to its wire form.
 * @param value Flag to convert.
 */
[[nodiscard]] constexpr std::uint32_t flag(bool value) noexcept {
    return value ? 1U : 0U;
}

/**
 * @brief Throws the exception a failed assembly status names.
 * @param status Status the Rust call returned.
 * @throws std::invalid_argument When an array or enumeration was bad.
 * @throws std::length_error When an output array was too small.
 * @throws std::runtime_error For anything else.
 */
void check_assembly(std::int32_t status) {
    if (status == 0) {
        return;
    }
    const std::string message =
        "the render frame could not be assembled (status " +
        std::to_string(status) + ")";
    const std::int32_t exception_class = (status >> 8) & 0xFF;
    if (exception_class == 2) {
        throw std::invalid_argument{message};
    }
    if (exception_class == 3) {
        throw std::length_error{message};
    }
    throw std::runtime_error{message};
}

/**
 * @brief Converts a particle effect's draw settings to their wire style.
 * @param draw Draw settings of an effect.
 */
[[nodiscard]] RenderBridgeParticleStyle
wire_style(const ParticleDraw& draw) noexcept {
    const std::uint32_t flags =
        (draw.self_shadow ? render_style_flag_self_shadow : 0U) |
        (draw.receive_shadows ? render_style_flag_receive_shadows : 0U) |
        (draw.cast_shadows ? render_style_flag_cast_shadows : 0U);
    return RenderBridgeParticleStyle{static_cast<std::uint32_t>(draw.sprite),
                                     static_cast<std::uint32_t>(draw.billboard),
                                     static_cast<std::uint32_t>(draw.shading),
                                     static_cast<std::uint32_t>(draw.blend),
                                     static_cast<std::uint32_t>(draw.layer),
                                     draw.size,
                                     draw.energy,
                                     draw.emission,
                                     draw.velocity_stretch,
                                     draw.soft_distance,
                                     draw.density,
                                     draw.ambient_share,
                                     draw.scatter_anisotropy,
                                     draw.scatter_floor,
                                     flags};
}

/**
 * @brief Describes a curve of an effect by pointers into its own storage.
 * @param curve Curve to describe.
 */
[[nodiscard]] FrameCurve wire_curve(const ParticleCurve& curve) noexcept {
    return FrameCurve{
        flag(curve.interpolation == ParticleCurveInterpolation::Smooth),
        curve.points.data(), curve.points.size()};
}

/**
 * @brief Describes a gradient of an effect by pointers into its own storage.
 * @param gradient Gradient to describe.
 */
[[nodiscard]] FrameGradient
wire_gradient(const ParticleGradient& gradient) noexcept {
    return FrameGradient{gradient.stops.data(), gradient.stops.size()};
}

/**
 * @brief Describes what a frame reads of a particle effect.
 * @param effect Effect to describe; it must outlive the description.
 */
[[nodiscard]] FrameEffect wire_effect(const ParticleEffectAsset& effect) {
    const ParticleParameter& scale =
        effect.parameter(ParticleParameterId::Scale);
    FrameEffect out{};
    out.amount = effect.amount;
    out.lifetime = effect.lifetime;
    out.local_coords = flag(effect.local_coords);
    out.wind_influence = effect.wind_influence;
    out.color = effect.color;
    out.draw = wire_style(effect.draw);
    out.field = bridge_field_settings(effect.field);
    out.light_enabled = flag(effect.light.enabled);
    out.light_color = effect.light.color;
    out.light_energy = effect.light.energy;
    out.light_range = effect.light.range;
    out.light_size = effect.light.size;
    out.light_flicker = effect.light.flicker;
    out.light_shadow = flag(effect.light.shadow);
    out.sub_at_collision =
        flag(effect.sub_emitter.mode == ParticleSubEmitterMode::AtCollision);
    out.scale_minimum = scale.minimum;
    out.scale_maximum = scale.maximum;
    out.scale_curve = wire_curve(scale.curve);
    out.alpha_curve = wire_curve(effect.alpha_curve);
    out.color_ramp = wire_gradient(effect.color_ramp);
    out.color_initial_ramp = wire_gradient(effect.color_initial_ramp);
    return out;
}

/**
 * @brief Describes the fields every light kind shares.
 * @param kind Wire kind: 0 directional, 1 point, 2 spot.
 * @param owner Entity that owns the light.
 * @param light Light to describe.
 */
[[nodiscard]] FrameLight wire_light(std::uint32_t kind, EntityHandle owner,
                                    const Light& light) noexcept {
    FrameLight out{};
    out.kind = kind;
    out.owner = owner;
    out.enabled = flag(light.enabled());
    out.transform = light.transform();
    out.color = light.color();
    out.energy = light.energy();
    out.shadow = flag(light.shadow_enabled());
    return out;
}

/**
 * @brief Describes the lights in the order a frame lists them: directional,
 * point, then spot.
 * @param scene Scene that holds the lights.
 */
[[nodiscard]] std::vector<FrameLight> wire_lights(const Scene& scene) {
    std::vector<FrameLight> lights;
    for (const DirectionalLightHandle handle : scene.directional_lights()) {
        const DirectionalLight& light = scene.directional_light(handle);
        FrameLight out =
            wire_light(0, scene.directional_light_entity(handle), light);
        out.angular_size = light.angular_size();
        out.sky_mode = static_cast<std::uint32_t>(light.sky_mode());
        out.cloud_shadow = flag(light.cloud_shadow_enabled());
        lights.push_back(out);
    }
    for (const PointLightHandle handle : scene.point_lights()) {
        const PointLight& light = scene.point_light(handle);
        FrameLight out = wire_light(1, scene.point_light_entity(handle), light);
        out.range = light.range();
        out.size = light.size();
        lights.push_back(out);
    }
    for (const SpotLightHandle handle : scene.spot_lights()) {
        const SpotLight& light = scene.spot_light(handle);
        FrameLight out = wire_light(2, scene.spot_light_entity(handle), light);
        out.range = light.range();
        out.size = light.size();
        out.spot_angle = light.angle();
        out.spot_blend = light.angle_blend();
        lights.push_back(out);
    }
    return lights;
}

/**
 * @brief Describes the settings of the environment that the lights read.
 * @param environment Scene environment.
 */
[[nodiscard]] FrameSky wire_sky(const Environment& environment) noexcept {
    FrameSky sky{};
    sky.physical = flag(environment.sky_model() == SkyModel::Physical);
    sky.haze = environment.sky_haze();
    sky.ground = environment.sky_ground_color();
    sky.atmosphere = environment.atmosphere();
    sky.clouds_enabled = flag(environment.clouds().enabled);
    sky.cloud_shadow = environment.clouds().shadow;
    return sky;
}

/**
 * @brief Describes the current camera, when the scene has one.
 * @param scene Scene that holds the camera.
 * @param input Input that receives the camera and its owner.
 */
void wire_camera(const Scene& scene, FrameInput& input) {
    const CameraHandle current = scene.current_camera();
    if (!scene.has_camera(current)) {
        return;
    }
    const Camera& camera = scene.camera(current);
    input.has_camera = 1U;
    input.camera_owner = scene.camera_entity(current);
    input.camera = FrameCamera{
        camera.transform(),
        flag(camera.projection_mode() == ProjectionMode::Orthographic),
        camera.fov_degrees(),
        camera.size(),
        camera.z_near(),
        camera.z_far(),
        flag(camera.keep_aspect() == KeepAspect::Width),
        camera.h_offset(),
        camera.v_offset()};
}

/** The effects and emitters a frame is assembled from, with the storage their
 * descriptions point into. */
struct EmitterWires {
    std::vector<FrameEffect> effects;
    std::vector<FrameEmitter> emitters;
    std::size_t particle_total{};
    std::unordered_map<std::uint64_t, std::int32_t> slots;

    /**
     * @brief Finds or adds the description of an effect.
     * @param world World that owns the effects.
     * @param handle Effect to describe.
     * @return Index of the description, or -1 when the effect is not live.
     */
    [[nodiscard]] std::int32_t slot_of(const ParticleWorld& world,
                                       ParticleEffectHandle handle) {
        if (!world.has_effect(handle)) {
            return -1;
        }
        const std::uint64_t key =
            (static_cast<std::uint64_t>(handle.index) << 32U) |
            handle.generation;
        const auto found = slots.find(key);
        if (found != slots.end()) {
            return found->second;
        }
        const auto slot = static_cast<std::int32_t>(effects.size());
        effects.push_back(wire_effect(world.effect(handle)));
        slots.emplace(key, slot);
        return slot;
    }

    /**
     * @brief Describes every emitter of a scene.
     * @param scene Scene that holds the emitters.
     */
    void gather(const Scene& scene) {
        const ParticleWorld& world = scene.particles();
        for (const ParticleEmitterHandle handle : scene.particle_emitters()) {
            const ParticleEmitter& emitter = world.emitter(handle);
            FrameEmitter out{};
            out.owner = scene.particle_emitter_entity(handle);
            out.enabled = flag(emitter.enabled());
            out.suspended = flag(emitter.suspended());
            out.effect = slot_of(world, emitter.effect());
            out.sub_effect = slot_of(world, world.sub_effect(emitter.effect()));
            out.transform = emitter.transform();
            out.tint = emitter.tint();
            out.seed = emitter.seed();
            out.amount_ratio = emitter.amount_ratio();
            out.emitting = flag(emitter.emitting());
            out.field_state = emitter.field_state();
            out.elapsed = emitter.elapsed();
            out.alive = emitter.alive();
            const std::span<const Particle> particles = emitter.particles();
            const std::span<const Particle> sub_particles =
                emitter.sub_particles();
            out.particles = particles.data();
            out.particle_count = particles.size();
            out.sub_particles = sub_particles.data();
            out.sub_particle_count = sub_particles.size();
            particle_total += particles.size() + sub_particles.size();
            emitters.push_back(out);
        }
    }
};

/**
 * @brief Copies the environment settings into their render description.
 * @param environment Scene environment.
 */
[[nodiscard]] RenderEnvironment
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

} // namespace

RenderFrame build_render_frame(const Scene& scene, Extent extent) {
    RenderFrame frame{};
    frame.extent = extent;

    FrameInput input{};
    input.extent_width = extent.width;
    input.extent_height = extent.height;
    wire_camera(scene, input);
    const std::vector<FrameLight> lights = wire_lights(scene);
    input.lights = lights.data();
    input.light_count = lights.size();
    input.sky = wire_sky(scene.environment());
    std::vector<EntityHandle> grid_owners;
    grid_owners.reserve(scene.voxel_grids().size());
    for (const VoxelGridHandle handle : scene.voxel_grids()) {
        grid_owners.push_back(scene.voxel_grid_entity(handle));
    }
    input.grid_owners = grid_owners.data();
    input.grid_count = grid_owners.size();
    EmitterWires emitters;
    emitters.gather(scene);
    input.effects = emitters.effects.data();
    input.effect_count = emitters.effects.size();
    input.emitters = emitters.emitters.data();
    input.emitter_count = emitters.emitters.size();
    input.wind = scene.particles().wind();

    RenderCamera camera{};
    std::vector<std::uint8_t> grid_active(grid_owners.size());
    frame.lights.resize(lights.size() + emitters.emitters.size());
    frame.particle_styles.resize(emitters.emitters.size() * 2);
    frame.particles.resize(emitters.particle_total);
    frame.particle_fields.resize(emitters.emitters.size());
    FrameOutput output{};
    output.camera = &camera;
    output.lights = frame.lights.data();
    output.light_capacity = frame.lights.size();
    output.grid_active = grid_active.data();
    output.styles = frame.particle_styles.data();
    output.style_capacity = frame.particle_styles.size();
    output.particles = frame.particles.data();
    output.particle_capacity = frame.particles.size();
    output.fields = frame.particle_fields.data();
    output.field_capacity = frame.particle_fields.size();
    check_assembly(
        voxel_frame_assemble(entity_world_token(scene), &input, &output));

    if (output.has_camera != 0U) {
        frame.camera = camera;
    }
    frame.lights.resize(output.light_count);
    frame.particle_styles.resize(output.style_count);
    frame.particles.resize(output.particle_count);
    frame.particle_fields.resize(output.field_count);

    frame.environment = make_render_environment(scene.environment());
    frame.weather = scene.weather();
    const WorldVolume& volume = scene.world_volume();
    frame.world_volume =
        RenderWorldVolume{volume.enabled(), volume.origin(), volume.dims()};

    frame.grids.reserve(grid_owners.size());
    std::size_t index = 0;
    for (const VoxelGridHandle handle : scene.voxel_grids()) {
        if (grid_active[index++] != 0U) {
            frame.grids.push_back(
                RenderGrid{handle, &scene.voxel_grid(handle)});
        }
    }
    return frame;
}

} // namespace voxel
