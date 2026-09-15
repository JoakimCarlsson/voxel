#include <optional>
#include <voxel/scene.hpp>
#include <voxel/scene_audio.hpp>

namespace voxel {

SceneAudioStats resolve_audio_obstruction(Scene& scene) {
    SceneAudioStats stats{};
    AudioWorld& audio = scene.audio();
    if (!audio.obstruction_settings().enabled) {
        return stats;
    }
    for (const AudioObstructionQuery& query : audio.obstruction_queries()) {
        ++stats.queries;
        RayCastQuery ray;
        ray.origin = query.listener;
        ray.translation = query.position - query.listener;
        const std::optional<SceneRayCastHit> hit = scene.ray_cast(ray);
        const bool blocked = hit.has_value() && hit->physics.fraction < 0.995F;
        if (blocked) {
            ++stats.obstructed;
        }
        audio.set_obstruction(query.source, blocked ? 1.0F : 0.0F);
    }
    return stats;
}

void submit_scene_audio(Scene& scene, float delta_seconds) {
    static_cast<void>(resolve_audio_obstruction(scene));
    scene.audio().update(delta_seconds);
}

} // namespace voxel
