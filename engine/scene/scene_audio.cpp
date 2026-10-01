#include <algorithm>
#include <array>
#include <optional>
#include <string>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/asset_meta.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_audio.hpp>

namespace voxel {
namespace {

/**
 * @brief Finds or loads the audio clip of an asset, streaming it when its
 * policy asks for that.
 * @param audio World that owns the clips.
 * @param assets Library the clip is loaded from.
 * @param reference Asset to load.
 * @return Handle of the clip, or an invalid handle if the reference is empty.
 */
[[nodiscard]] AudioClipHandle clip_handle(AudioWorld& audio,
                                          AssetLibrary& assets,
                                          const AssetReference& reference) {
    if (!reference.asset.valid()) {
        return {};
    }
    const AudioClipHandle known = audio.find_asset_clip(reference.asset);
    if (known.valid()) {
        return known;
    }
    const std::string path = assets.resolve(reference);
    const AudioClipInfo& info = assets.audio_clip_info(path);
    const std::optional<AssetMeta> meta = load_asset_meta(assets.root() / path);
    const AudioStreamPolicy wanted =
        meta.has_value() ? meta->audio_policy : AudioStreamPolicy::Automatic;
    const AudioClipHandle loaded =
        resolved_stream_policy(wanted, info) == AudioStreamPolicy::Stream
            ? audio.add_streaming_clip(assets.root() / path)
            : audio.add_clip(assets.audio_clip(path));
    audio.bind_asset_clip(reference.asset, loaded);
    return loaded;
}

/**
 * @brief Returns whether a name is one of the built-in audio buses.
 * @param name Bus name to test.
 */
[[nodiscard]] bool known_audio_bus(std::string_view name) {
    const std::array<std::string_view, 5> known{
        audio_buses::master, audio_buses::music, audio_buses::effects,
        audio_buses::ambient, audio_buses::ui};
    return std::ranges::find(known, name) != known.end();
}

} // namespace

AudioResourceHandle audio_resource_handle(AudioWorld& audio,
                                          AssetLibrary& assets,
                                          const AssetReference& reference) {
    if (!reference.asset.valid()) {
        return {};
    }
    const AudioResourceHandle known =
        audio.find_asset_resource(reference.asset);
    if (known.valid()) {
        return known;
    }
    const std::string path = assets.resolve(reference);
    AudioResourceHandle created{};
    if (path.size() >= audio_resource_extension.size() &&
        path.compare(path.size() - audio_resource_extension.size(),
                     audio_resource_extension.size(),
                     audio_resource_extension) == 0) {
        const AudioResourceAsset& asset = assets.audio_resource(path);
        std::vector<AudioClipHandle> clips;
        clips.reserve(asset.entries.size());
        for (const AudioResourceEntry& entry : asset.entries) {
            clips.push_back(clip_handle(audio, assets, entry.clip));
        }
        created = audio.add_resource(asset, clips);
    } else {
        created =
            audio.add_clip_resource(clip_handle(audio, assets, reference));
    }
    audio.bind_asset_resource(reference.asset, created);
    return created;
}

std::vector<DocumentDiagnostic>
validate_audio_document(const EntityDocument& document,
                        const ComponentRegistry& registry) {
    std::vector<DocumentDiagnostic> out;
    const ComponentTypeDescriptor* listener_type =
        registry.find(component_keys::audio_listener);
    std::vector<Guid> listeners;
    for (const EntityRecord& entity : document.entities) {
        for (const ComponentRecord& component : entity.components) {
            if (component.type == component_keys::audio_listener) {
                if (component.enabled && entity.active &&
                    property_bool(component, "active", true)) {
                    listeners.push_back(entity.id);
                }
                continue;
            }
            if (component.type != component_keys::audio_source &&
                component.type != component_keys::audio_zone) {
                continue;
            }
            if (component.type == component_keys::audio_source) {
                const float minimum =
                    property_float(component, "minimum_distance", 1.0F);
                const float maximum =
                    property_float(component, "maximum_distance", 100.0F);
                if (minimum <= 0.0F || maximum < minimum) {
                    out.push_back(DocumentDiagnostic{
                        DiagnosticSeverity::Error,
                        "audio source " + entity.name +
                            " has an inverted or non-positive distance range",
                        entity.id, component.id});
                }
                const float inner =
                    property_float(component, "cone_inner_degrees", 360.0F);
                const float outer =
                    property_float(component, "cone_outer_degrees", 360.0F);
                if (inner < 0.0F || outer < inner || outer > 360.0F) {
                    out.push_back(
                        DocumentDiagnostic{DiagnosticSeverity::Error,
                                           "audio source " + entity.name +
                                               " has an invalid cone range",
                                           entity.id, component.id});
                }
                const std::string bus = property_string(component, "bus", {});
                if (!bus.empty() && !known_audio_bus(bus)) {
                    out.push_back(
                        DocumentDiagnostic{DiagnosticSeverity::Error,
                                           "audio source " + entity.name +
                                               " routes to unknown bus " + bus,
                                           entity.id, component.id});
                }
                continue;
            }
            const Vec3 half = property_vec3(component, "half_extents",
                                            Vec3{2.0F, 2.0F, 2.0F});
            if (half.x < 0.0F || half.y < 0.0F || half.z < 0.0F) {
                out.push_back(DocumentDiagnostic{
                    DiagnosticSeverity::Error,
                    "audio zone " + entity.name + " has negative half extents",
                    entity.id, component.id});
            }
        }
    }
    if (listener_type != nullptr && listeners.size() > 1) {
        for (const Guid entity : listeners) {
            out.push_back(DocumentDiagnostic{
                DiagnosticSeverity::Error,
                "more than one audio listener is active in this document",
                entity, Guid{}});
        }
    }
    return out;
}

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
