#include <voxel/scene_asset.hpp>

namespace voxel {

void apply_environment(const EnvironmentSettings& settings,
                       Environment& environment) {
    environment.set_background_mode(settings.background_mode);
    environment.set_background_color(settings.background);
    environment.set_sky_top_color(settings.sky_top);
    environment.set_sky_horizon_color(settings.sky_horizon);
    environment.set_sky_ground_color(settings.sky_ground);
    environment.set_sky_energy(settings.sky_energy);
    environment.set_ambient_source(settings.ambient_source);
    environment.set_ambient_color(settings.ambient);
    environment.set_ambient_energy(settings.ambient_energy);
    environment.set_ambient_occlusion_enabled(settings.ambient_occlusion);
    environment.set_ambient_occlusion_distance(
        settings.ambient_occlusion_distance);
    environment.set_ambient_occlusion_intensity(
        settings.ambient_occlusion_intensity);
    environment.set_soft_shadows_enabled(settings.soft_shadows_enabled);
    environment.set_shadow_softness(settings.shadow_softness);
    environment.set_taa_enabled(settings.taa_enabled);
    environment.set_taa_history_weight(settings.taa_history_weight);
    environment.set_bloom_enabled(settings.bloom_enabled);
    environment.set_bloom_threshold(settings.bloom_threshold);
    environment.set_bloom_intensity(settings.bloom_intensity);
    environment.set_exposure(settings.exposure);
    environment.set_tonemapper(settings.tonemapper);
    environment.set_fog(settings.fog);
}

EnvironmentSettings environment_settings(const Environment& environment) {
    EnvironmentSettings settings{};
    settings.background_mode = environment.background_mode();
    settings.background = environment.background_color();
    settings.sky_top = environment.sky_top_color();
    settings.sky_horizon = environment.sky_horizon_color();
    settings.sky_ground = environment.sky_ground_color();
    settings.sky_energy = environment.sky_energy();
    settings.ambient_source = environment.ambient_source();
    settings.ambient = environment.ambient_color();
    settings.ambient_energy = environment.ambient_energy();
    settings.ambient_occlusion = environment.ambient_occlusion_enabled();
    settings.ambient_occlusion_distance =
        environment.ambient_occlusion_distance();
    settings.ambient_occlusion_intensity =
        environment.ambient_occlusion_intensity();
    settings.soft_shadows_enabled = environment.soft_shadows_enabled();
    settings.shadow_softness = environment.shadow_softness();
    settings.taa_enabled = environment.taa_enabled();
    settings.taa_history_weight = environment.taa_history_weight();
    settings.bloom_enabled = environment.bloom_enabled();
    settings.bloom_threshold = environment.bloom_threshold();
    settings.bloom_intensity = environment.bloom_intensity();
    settings.exposure = environment.exposure();
    settings.tonemapper = environment.tonemapper();
    settings.fog = environment.fog();
    return settings;
}

} // namespace voxel
