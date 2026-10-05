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

/** Counts of obstruction queries resolved in one update. */
struct SceneAudioStats {
    std::size_t queries{};
    std::size_t obstructed{};
};

/**
 * @brief Finds the world's resource for an asset, loading its clips and
 * registering it on first use.
 * @return The resource handle, or an invalid handle when the reference has no
 * asset.
 */
[[nodiscard]] AudioResourceHandle
audio_resource_handle(AudioWorld& audio, AssetLibrary& assets,
                      const AssetReference& reference);
/**
 * @brief Reports invalid audio sources and zones and more than one active
 * listener.
 * @return The diagnostics found in the document.
 */
[[nodiscard]] std::vector<DocumentDiagnostic>
validate_audio_document(const EntityDocument& document,
                        const ComponentRegistry& registry);
/**
 * @brief Ray casts from the listener to each queried source and sets its
 * obstruction to 1 when blocked, else 0.
 * @return Query and obstructed counts; zero when obstruction is disabled.
 */
[[nodiscard]] SceneAudioStats resolve_audio_obstruction(Scene& scene);
/**
 * @brief Resolves obstruction and advances the scene's audio world.
 * @param delta_seconds Time elapsed since the previous update.
 */
void submit_scene_audio(Scene& scene, float delta_seconds);

} // namespace voxel
