#pragma once

#include <cstddef>
#include <voxel/audio_world.hpp>

namespace voxel {

class Scene;

struct SceneAudioStats {
    std::size_t queries{};
    std::size_t obstructed{};
};

[[nodiscard]] SceneAudioStats resolve_audio_obstruction(Scene& scene);
void submit_scene_audio(Scene& scene, float delta_seconds);

} // namespace voxel
