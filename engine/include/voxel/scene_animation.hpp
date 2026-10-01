#pragma once

#include <string>
#include <vector>
#include <voxel/animation.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/property.hpp>

namespace voxel {

class AssetLibrary;

/**
 * @brief Finds the world's clip for an asset, loading and registering it on
 * first use.
 * @return The clip handle, or an invalid handle when the reference has no
 * asset.
 */
[[nodiscard]] AnimationClipHandle
animation_clip_handle(AnimationWorld& animations, AssetLibrary& assets,
                      const AssetReference& reference);
/**
 * @brief Reports animation player problems: empty clip slots, autoplay without
 * clips and zero speed.
 * @return The diagnostics, empty when the registry has no animation player
 * type.
 */
[[nodiscard]] std::vector<DocumentDiagnostic>
validate_animation_document(const EntityDocument& document,
                            const ComponentRegistry& registry);

} // namespace voxel
