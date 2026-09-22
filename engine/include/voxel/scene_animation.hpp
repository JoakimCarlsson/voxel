#pragma once

#include <string>
#include <vector>
#include <voxel/animation.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/property.hpp>

namespace voxel {

class AssetLibrary;

[[nodiscard]] AnimationClipHandle
animation_clip_handle(AnimationWorld& animations, AssetLibrary& assets,
                      const AssetReference& reference);
[[nodiscard]] std::vector<DocumentDiagnostic>
validate_animation_document(const EntityDocument& document,
                            const ComponentRegistry& registry);

} // namespace voxel
