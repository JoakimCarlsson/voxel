#pragma once

#include <voxel/audio_zone.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/environment.hpp>
#include <voxel/guid.hpp>
#include <voxel/math.hpp>
#include <voxel/physics_world.hpp>
#include <voxel/voxel_body.hpp>

namespace voxel {

/** Authored environment, sky, exposure and post-processing settings. */
struct EnvironmentSettings {
    BackgroundMode background_mode{BackgroundMode::Color};
    Color background{0.018F, 0.024F, 0.035F};
    SkyModel sky_model{SkyModel::Gradient};
    Color sky_top{0.25F, 0.45F, 0.85F};
    Color sky_horizon{0.65F, 0.75F, 0.90F};
    Color sky_ground{0.20F, 0.18F, 0.16F};
    float sky_energy{1.0F};
    float sky_haze{1.0F};
    float star_energy{};
    Vec3 star_axis{1.0F, 0.0F, 0.0F};
    float star_rotation{};
    AmbientSource ambient_source{AmbientSource::Sky};
    Color ambient{0.35F, 0.38F, 0.45F};
    float ambient_energy{1.0F};
    bool ambient_occlusion{true};
    float ambient_occlusion_distance{2.4F};
    float ambient_occlusion_intensity{1.0F};
    bool soft_shadows_enabled{true};
    float shadow_softness{1.0F};
    bool taa_enabled{true};
    float taa_history_weight{0.92F};
    bool bloom_enabled{true};
    float bloom_threshold{1.0F};
    float bloom_intensity{0.08F};
    float exposure{1.0F};
    ExposureMode exposure_mode{ExposureMode::Manual};
    AutoExposure auto_exposure{};
    Tonemapper tonemapper{Tonemapper::Aces};
    Fog fog{};
    Clouds clouds{};
    Atmosphere atmosphere{};

    /** @brief Compares every setting. */
    [[nodiscard]] bool
    operator==(const EnvironmentSettings&) const noexcept = default;
};

/** Authored scene-wide settings. */
struct SceneSettings {
    EnvironmentSettings environment{};
    AudioEnvironment acoustics{};
    PhysicsSettings physics{};
    DestructionSettings destruction{};
    Guid starting_camera{};

    /** @return True when every authored physics setting equals the other's,
     * ignoring runtime-only ones such as thread count. */
    [[nodiscard]] bool
    same_physics(const PhysicsSettings& other) const noexcept {
        return physics.gravity == other.gravity &&
               physics.fixed_step_seconds == other.fixed_step_seconds &&
               physics.substeps == other.substeps &&
               physics.max_steps_per_frame == other.max_steps_per_frame &&
               physics.contact_hertz == other.contact_hertz &&
               physics.contact_damping_ratio == other.contact_damping_ratio &&
               physics.contact_push_out_speed == other.contact_push_out_speed &&
               physics.restitution_threshold == other.restitution_threshold &&
               physics.linear_slop == other.linear_slop &&
               physics.sleep_velocity_threshold ==
                   other.sleep_velocity_threshold &&
               physics.sleep_angular_velocity_threshold ==
                   other.sleep_angular_velocity_threshold &&
               physics.time_to_sleep == other.time_to_sleep &&
               physics.sleeping_enabled == other.sleeping_enabled &&
               physics.continuous_enabled == other.continuous_enabled;
    }

    /** @brief Compares all authored settings, using same_physics for physics.
     */
    [[nodiscard]] bool operator==(const SceneSettings& other) const noexcept {
        return environment == other.environment &&
               acoustics == other.acoustics && same_physics(other.physics) &&
               destruction.enabled == other.destruction.enabled &&
               destruction.minimum_impact_speed ==
                   other.destruction.minimum_impact_speed &&
               destruction.stress_falloff_radius ==
                   other.destruction.stress_falloff_radius &&
               destruction.maximum_damage_radius ==
                   other.destruction.maximum_damage_radius &&
               starting_camera == other.starting_camera;
    }
};

/** A scene document with its settings. */
struct SceneAsset {
    Guid id{};
    EntityDocument content;
    SceneSettings settings{};

    /** @brief Compares id, content and settings. */
    [[nodiscard]] bool operator==(const SceneAsset&) const noexcept = default;
};

/** A prefab document. */
struct PrefabAsset {
    Guid id{};
    EntityDocument content;

    /** @brief Compares id and content. */
    [[nodiscard]] bool operator==(const PrefabAsset&) const noexcept = default;
};

/** A user interface document. */
struct UiAsset {
    Guid id{};
    EntityDocument content;

    /** @brief Compares id and content. */
    [[nodiscard]] bool operator==(const UiAsset&) const noexcept = default;
};

/** @brief Copies every setting into the environment. */
void apply_environment(const EnvironmentSettings& settings,
                       Environment& environment);
/** @return The settings currently held by the environment. */
[[nodiscard]] EnvironmentSettings
environment_settings(const Environment& environment);

} // namespace voxel
