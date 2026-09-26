#pragma once

#include <vector>
#include <voxel/entity_document.hpp>
#include <voxel/particles.hpp>
#include <voxel/property.hpp>

namespace voxel {

class AssetLibrary;

[[nodiscard]] ParticleEffectHandle
particle_effect_handle(ParticleWorld& particles, AssetLibrary& assets,
                       const AssetReference& reference);
void reload_particle_effect(ParticleWorld& particles, AssetLibrary& assets,
                            Guid asset, const ParticleEffectAsset& effect);
[[nodiscard]] std::vector<DocumentDiagnostic>
validate_particles_document(const EntityDocument& document,
                            const ComponentRegistry& registry);

} // namespace voxel
