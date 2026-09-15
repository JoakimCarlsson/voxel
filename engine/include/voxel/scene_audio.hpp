#pragma once

#include <cstddef>
#include <span>
#include <vector>
#include <voxel/audio_world.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/property.hpp>

namespace voxel {

class AssetLibrary;
class Scene;

struct SceneAudioStats {
    std::size_t queries{};
    std::size_t obstructed{};
};

[[nodiscard]] AudioResourceHandle
audio_resource_handle(AudioWorld& audio, AssetLibrary& assets,
                      const AssetReference& reference);
[[nodiscard]] std::vector<DocumentDiagnostic>
validate_audio_document(const EntityDocument& document,
                        const ComponentRegistry& registry);
[[nodiscard]] SceneAudioStats resolve_audio_obstruction(Scene& scene);
void submit_scene_audio(Scene& scene, float delta_seconds);

} // namespace voxel
