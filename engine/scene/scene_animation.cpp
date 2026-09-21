#include <string>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/scene_animation.hpp>

namespace voxel {

AnimationClipHandle animation_clip_handle(AnimationWorld& animations,
                                          AssetLibrary& assets,
                                          const AssetReference& reference) {
    if (!reference.asset.valid()) {
        return {};
    }
    const AnimationClipHandle known =
        animations.find_asset_clip(reference.asset);
    if (known.valid()) {
        return known;
    }
    const AnimationClipHandle created =
        animations.add_clip(assets.animation_clip(reference));
    animations.bind_asset_clip(reference.asset, created);
    return created;
}

std::vector<DocumentDiagnostic>
validate_animation_document(const EntityDocument& document,
                            const ComponentRegistry& registry) {
    std::vector<DocumentDiagnostic> out;
    if (registry.find(component_keys::animation_player) == nullptr) {
        return out;
    }
    for (const EntityRecord& entity : document.entities) {
        for (const ComponentRecord& component : entity.components) {
            if (component.type != component_keys::animation_player) {
                continue;
            }
            const PropertyValue* clips = component.find("clips");
            const std::size_t count =
                clips != nullptr ? clips->items.size() : 0;
            std::size_t named = 0;
            for (std::size_t index = 0; index < count; ++index) {
                if (clips->items[index].asset.asset.valid()) {
                    ++named;
                    continue;
                }
                out.push_back(DocumentDiagnostic{
                    DiagnosticSeverity::Warning,
                    entity.name + " has an animation clip slot with no clip",
                    entity.id, component.id});
            }
            if (!property_string(component, "autoplay").empty() && named == 0) {
                out.push_back(DocumentDiagnostic{
                    DiagnosticSeverity::Error,
                    entity.name + " autoplays an animation but has no clips",
                    entity.id, component.id});
            }
            if (property_float(component, "speed", 1.0F) == 0.0F) {
                out.push_back(DocumentDiagnostic{
                    DiagnosticSeverity::Warning,
                    entity.name + " has an animation speed of zero", entity.id,
                    component.id});
            }
        }
    }
    return out;
}

} // namespace voxel
