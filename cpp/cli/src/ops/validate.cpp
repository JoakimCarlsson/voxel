#include "command/workspace.hpp"
#include "document/document_edit.hpp"
#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <system_error>
#include <utility>
#include <vector>
#include <voxel/animation_clip.hpp>
#include <voxel/asset_meta.hpp>
#include <voxel/audio_clip.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/project_tree.hpp>
#include <voxel/scene_animation.hpp>
#include <voxel/scene_audio.hpp>
#include <voxel/scene_particles.hpp>

namespace voxel::cli {
namespace {

/** @brief One finding of project validation. */
struct Problem {
    std::string severity;
    std::string message;
    std::string address;
};

/**
 * @brief Appends a problem as a row.
 * @param out The array of rows.
 * @param problem The problem.
 */
void add_problem(Value& out, Problem problem) {
    Value row = Value::object();
    row.set("severity", std::move(problem.severity));
    row.set("message", std::move(problem.message));
    row.set("address", std::move(problem.address));
    out.push(std::move(row));
}

/** @brief The document, entity and component a property belongs to. */
struct PropertySite {
    std::string relative;
    Guid entity{};
    std::string component;
};

/**
 * @brief Reports an asset or entity reference that points at nothing.
 * @param out The array of rows.
 * @param context The command context.
 * @param document The document holding the property.
 * @param site The property's owner.
 * @param entry The property.
 */
void check_property(Value& out, Context& context,
                    const EntityDocument& document, const PropertySite& site,
                    const PropertyEntry& entry) {
    const PropertyValue& value = entry.value;
    std::string path = site.component;
    path += '.';
    path += entry.key;
    if (value.type == PropertyType::AssetRef && value.asset.asset.valid() &&
        context.assets().index().path_for(value.asset.asset).empty()) {
        std::string message = path;
        message += " points at a missing asset ";
        message += value.asset.last_known_path.empty()
                       ? to_string(value.asset.asset)
                       : value.asset.last_known_path;
        add_problem(out, Problem{"error", std::move(message),
                                 format_address(site.relative, site.entity)});
    }
    if ((value.type == PropertyType::EntityRef ||
         value.type == PropertyType::ComponentRef) &&
        value.entity.entity.valid() && value.entity.instances.empty() &&
        !has_node(document, value.entity.entity)) {
        std::string message = path;
        message += " points at a node this document does not have";
        add_problem(out, Problem{"error", std::move(message),
                                 format_address(site.relative, site.entity)});
    }
}

/**
 * @brief Reports a prefab instance whose prefab is missing or whose overrides
 * no longer match it.
 * @param out The array of rows.
 * @param context The command context.
 * @param relative The document path.
 * @param instance The prefab instance.
 */
void check_instance(Value& out, Context& context, const std::string& relative,
                    const PrefabInstanceRecord& instance) {
    const std::string source_path =
        instance.prefab.asset.valid()
            ? context.assets().index().path_for(instance.prefab.asset)
            : instance.prefab.last_known_path;
    if (source_path.empty()) {
        add_problem(out,
                    Problem{"error",
                            "The prefab instance points at a missing prefab",
                            format_address(relative, instance.id)});
        return;
    }
    Failure inner;
    const OpenDocument* source = open_document(context, source_path, inner);
    if (source == nullptr) {
        add_problem(out, Problem{"error", inner.message,
                                 format_address(relative, instance.id)});
        return;
    }
    for (const authoring::OverrideDiagnostic& problem :
         authoring::orphaned_overrides(instance, source->document.content(),
                                       context.registry())) {
        add_problem(out, Problem{"error", problem.message,
                                 format_address(relative, instance.id,
                                                problem.value.entity)});
    }
}

/**
 * @brief Validates a scene, prefab or interface: structure, domain diagnostics,
 * references and prefab instances.
 * @param out The array of rows.
 * @param context The command context.
 * @param relative The document path.
 */
void check_document(Value& out, Context& context, const std::string& relative) {
    Failure failure;
    const OpenDocument* open = open_document(context, relative, failure);
    if (open == nullptr) {
        add_problem(out, Problem{"error", failure.message, relative});
        return;
    }
    const EntityDocument& document = open->document.content();
    std::vector<DocumentDiagnostic> problems =
        validate_document(document, context.registry());
    for (DocumentDiagnostic& entry :
         validate_audio_document(document, context.registry())) {
        problems.push_back(std::move(entry));
    }
    for (DocumentDiagnostic& entry :
         validate_animation_document(document, context.registry())) {
        problems.push_back(std::move(entry));
    }
    for (DocumentDiagnostic& entry :
         validate_particles_document(document, context.registry())) {
        problems.push_back(std::move(entry));
    }
    for (const DocumentDiagnostic& entry : problems) {
        add_problem(out, Problem{entry.severity == DiagnosticSeverity::Error
                                     ? "error"
                                     : "warning",
                                 entry.message,
                                 entry.entity.valid()
                                     ? format_address(relative, entry.entity)
                                     : relative});
    }
    for (const EntityRecord& entity : document.entities) {
        for (const ComponentRecord& record : entity.components) {
            const PropertySite site{relative, entity.id, record.type};
            for (const PropertyEntry& entry : record.properties) {
                check_property(out, context, document, site, entry);
            }
        }
    }
    for (const PrefabInstanceRecord& instance : document.instances) {
        check_instance(out, context, relative, instance);
    }
}

/**
 * @brief Reports the validation problems of an animation clip file.
 * @param out The array of rows.
 * @param entry The file.
 */
void check_animation_clip(Value& out, const ProjectEntry& entry) {
    try {
        const AnimationClipAsset clip = load_animation_clip(entry.absolute);
        for (const std::string& problem : validate_animation_clip(clip)) {
            add_problem(out, Problem{"error", problem, entry.relative});
        }
    } catch (const std::exception& problem) {
        add_problem(
            out, Problem{"error", std::string{problem.what()}, entry.relative});
    }
}

/**
 * @brief Reports the validation problems of a particle effect file and a
 * missing sub emitter effect.
 * @param out The array of rows.
 * @param context The command context.
 * @param entry The file.
 */
void check_particle_effect(Value& out, Context& context,
                           const ProjectEntry& entry) {
    try {
        const ParticleEffectAsset effect = load_particle_effect(entry.absolute);
        for (const std::string& problem : validate_particle_effect(effect)) {
            add_problem(out, Problem{"error", problem, entry.relative});
        }
        const AssetReference& sub = effect.sub_emitter.effect;
        if (effect.sub_emitter.mode != ParticleSubEmitterMode::Disabled &&
            sub.asset.valid() &&
            context.assets().index().path_for(sub.asset).empty()) {
            add_problem(out, Problem{"error",
                                     "The sub emitter points at a missing "
                                     "effect " +
                                         sub.last_known_path,
                                     entry.relative});
        }
    } catch (const std::exception& problem) {
        add_problem(out, Problem{"error", problem.what(), entry.relative});
    }
}

/**
 * @brief Reports the validation problems of an audio resource file and entries
 * with missing clips.
 * @param out The array of rows.
 * @param context The command context.
 * @param entry The file.
 */
void check_audio_resource(Value& out, Context& context,
                          const ProjectEntry& entry) {
    try {
        const AudioResourceAsset asset = load_audio_resource(entry.absolute);
        for (const std::string& problem : validate_audio_resource(asset)) {
            add_problem(out, Problem{"error", problem, entry.relative});
        }
        for (const AudioResourceEntry& row : asset.entries) {
            if (!row.clip.asset.valid()) {
                continue;
            }
            if (context.assets().index().path_for(row.clip.asset).empty()) {
                add_problem(out,
                            Problem{"error",
                                    "The selection entry points at a missing "
                                    "clip " +
                                        row.clip.last_known_path,
                                    entry.relative});
            }
        }
    } catch (const std::exception& problem) {
        add_problem(out, Problem{"error", problem.what(), entry.relative});
    }
}

/**
 * @brief Reports an audio clip that cannot be decoded or has no samples.
 * @param out The array of rows.
 * @param entry The file.
 */
void check_audio_clip(Value& out, const ProjectEntry& entry) {
    if (!audio_decoding_available(audio_format_of(entry.absolute))) {
        add_problem(out, Problem{"warning",
                                 "This build cannot decode this audio format",
                                 entry.relative});
        return;
    }
    try {
        const AudioClip clip = load_audio_clip(entry.absolute);
        if (clip.frames().value <= 0) {
            add_problem(out, Problem{"warning", "The clip has no samples",
                                     entry.relative});
        }
    } catch (const std::exception& problem) {
        add_problem(out, Problem{"error", problem.what(), entry.relative});
    }
}

/**
 * @brief Reports assets without a .meta sidecar and sidecars whose asset is
 * gone.
 * @param out The array of rows.
 * @param tree The scanned project files.
 */
void check_sidecars(Value& out, const ProjectTree& tree) {
    std::error_code problem;
    for (const ProjectEntry& entry : tree.files()) {
        if (is_asset_path(entry.absolute)) {
            if (!load_asset_meta(entry.absolute).has_value()) {
                add_problem(
                    out,
                    Problem{"warning",
                            "No .meta sidecar, so nothing can reference it",
                            entry.relative});
            }
            continue;
        }
        if (entry.absolute.extension() != ".meta") {
            continue;
        }
        std::filesystem::path owner = entry.absolute;
        owner.replace_extension();
        if (!std::filesystem::exists(owner, problem)) {
            add_problem(out,
                        Problem{"error", "Orphaned .meta: its asset is gone",
                                entry.relative});
        }
    }
}

} // namespace

OpResult validate_project(Context& context, const Invocation&) {
    Value out = Value::array();
    AssetIndex& index = context.assets().index();
    for (const std::string& duplicate : index.duplicates()) {
        std::string message = "Two assets carry the same identity: ";
        message += duplicate;
        add_problem(out, Problem{"error", std::move(message), duplicate});
    }

    ProjectTree tree;
    tree.set_root(context.asset_root());
    tree.rescan();
    check_sidecars(out, tree);
    for (const ProjectEntry& entry : tree.files()) {
        if (is_document_entry(entry.kind)) {
            check_document(out, context, entry.relative);
        } else if (entry.kind == EntryKind::AudioResource) {
            check_audio_resource(out, context, entry);
        } else if (entry.kind == EntryKind::Audio) {
            check_audio_clip(out, entry);
        } else if (entry.kind == EntryKind::Animation) {
            check_animation_clip(out, entry);
        } else if (entry.kind == EntryKind::Particles) {
            check_particle_effect(out, context, entry);
        }
    }

    OpResult result = rows(std::move(out));
    for (const Value& row : result.value.items()) {
        const Value* severity = row.find("severity");
        if (severity != nullptr && severity->as_text() == "error") {
            result.failure = Failure{ExitCode::Validation,
                                     "project_invalid",
                                     "The project has errors",
                                     {},
                                     {}};
            break;
        }
    }
    return result;
}

} // namespace voxel::cli
