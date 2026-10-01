#pragma once

#include <vector>
#include <voxel/entity_document.hpp>
#include <voxel/particles.hpp>
#include <voxel/property.hpp>

namespace voxel {

class AssetLibrary;

/**
 * @brief Finds the world's effect for an asset, adding it on first use and
 * reloading it when the asset changed.
 * @return The effect handle, or an invalid handle when the reference has no
 * asset.
 */
[[nodiscard]] ParticleEffectHandle
particle_effect_handle(ParticleWorld& particles, AssetLibrary& assets,
                       const AssetReference& reference);
/** @brief Replaces a registered effect with new asset content, resolving its
 * sub effect; does nothing when the asset is not registered. */
void reload_particle_effect(ParticleWorld& particles, AssetLibrary& assets,
                            Guid asset, const ParticleEffectAsset& effect);
/**
 * @brief Reports problems with particle emitter components in the document.
 * @return The diagnostics, empty when the registry has no particle emitter
 * type.
 */
[[nodiscard]] std::vector<DocumentDiagnostic>
validate_particles_document(const EntityDocument& document,
                            const ComponentRegistry& registry);

} // namespace voxel
