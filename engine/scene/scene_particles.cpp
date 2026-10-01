#include <exception>
#include <string>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/scene_particles.hpp>

namespace voxel {
namespace {

[[nodiscard]] ParticleEffectHandle
/**
 * @brief Finds or creates the effect that an effect's sub emitter spawns.
 * @param particles World that owns the effects.
 * @param assets Library the sub effect is loaded from.
 * @param effect Effect whose sub emitter is resolved.
 * @return Handle of the sub effect, or an invalid handle if there is none or it fails to load.
 */
resolve_sub_effect(ParticleWorld& particles, AssetLibrary& assets,
                   const ParticleEffectAsset& effect) {
    const ParticleSubEmitter& sub = effect.sub_emitter;
    if (sub.mode == ParticleSubEmitterMode::Disabled ||
        !sub.effect.asset.valid() || sub.effect.asset == effect.id) {
        return {};
    }
    const ParticleEffectHandle known =
        particles.find_asset_effect(sub.effect.asset);
    if (known.valid()) {
        return known;
    }
    try {
        const ParticleEffectHandle created =
            particles.add_effect(assets.particle_effect(sub.effect));
        particles.bind_asset_effect(sub.effect.asset, created);
        return created;
    } catch (const std::exception&) {
        return {};
    }
}

} // namespace

ParticleEffectHandle particle_effect_handle(ParticleWorld& particles,
                                            AssetLibrary& assets,
                                            const AssetReference& reference) {
    if (!reference.asset.valid()) {
        return {};
    }
    const ParticleEffectAsset& effect = assets.particle_effect(reference);
    const ParticleEffectHandle known =
        particles.find_asset_effect(reference.asset);
    if (known.valid()) {
        if (!(particles.effect(known) == effect)) {
            reload_particle_effect(particles, assets, reference.asset, effect);
        }
        return known;
    }
    const ParticleEffectHandle created = particles.add_effect(
        effect, resolve_sub_effect(particles, assets, effect));
    particles.bind_asset_effect(reference.asset, created);
    return created;
}

void reload_particle_effect(ParticleWorld& particles, AssetLibrary& assets,
                            Guid asset, const ParticleEffectAsset& effect) {
    const ParticleEffectHandle handle = particles.find_asset_effect(asset);
    if (!handle.valid()) {
        return;
    }
    particles.replace_effect(handle, effect,
                             resolve_sub_effect(particles, assets, effect));
}

std::vector<DocumentDiagnostic>
validate_particles_document(const EntityDocument& document,
                            const ComponentRegistry& registry) {
    std::vector<DocumentDiagnostic> out;
    if (registry.find(component_keys::particle_emitter) == nullptr) {
        return out;
    }
    for (const EntityRecord& entity : document.entities) {
        for (const ComponentRecord& component : entity.components) {
            if (component.type != component_keys::particle_emitter) {
                continue;
            }
            if (!property_asset(component, "effect").asset.valid()) {
                out.push_back(DocumentDiagnostic{
                    DiagnosticSeverity::Warning,
                    entity.name + " has a particle emitter with no effect",
                    entity.id, component.id});
            }
            if (property_float(component, "speed_scale", 1.0F) <= 0.0F) {
                out.push_back(DocumentDiagnostic{
                    DiagnosticSeverity::Warning,
                    entity.name + " has a particle speed scale of zero",
                    entity.id, component.id});
            }
            if (property_float(component, "amount_ratio", 1.0F) <= 0.0F) {
                out.push_back(DocumentDiagnostic{
                    DiagnosticSeverity::Warning,
                    entity.name + " emits no particles: its amount ratio is "
                                  "zero",
                    entity.id, component.id});
            }
        }
    }
    return out;
}

} // namespace voxel
