#include "app/authoring.hpp"
#include "app/subsystem.hpp"
#include "subsystems/audio/audio_preview.hpp"
#include "subsystems/audio/audio_resource_editor.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <filesystem>
#include <string>
#include <system_error>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::editor::test {
namespace {

[[nodiscard]] std::filesystem::path scratch(const char* name) {
    std::error_code failed;
    const std::filesystem::path directory =
        std::filesystem::temp_directory_path(failed) / "voxel_editor_audio";
    std::filesystem::create_directories(directory, failed);
    return directory / name;
}

[[nodiscard]] bool has_panel(const SubsystemRegistry& registry,
                             std::string_view id) {
    for (const std::unique_ptr<PanelContribution>& panel : registry.panels()) {
        if (panel->id() == id) {
            return true;
        }
    }
    return false;
}

} // namespace

void test_audio_editor() {
    SubsystemRegistry subsystems;
    register_builtin_subsystems(subsystems);
    VOXEL_CHECK(subsystems.inspector(component_keys::audio_source) != nullptr);
    VOXEL_CHECK(subsystems.inspector(component_keys::audio_listener) !=
                nullptr);
    VOXEL_CHECK(subsystems.inspector(component_keys::audio_zone) != nullptr);
    VOXEL_CHECK(subsystems.has_gizmo(component_keys::audio_source));
    VOXEL_CHECK(subsystems.has_gizmo(component_keys::audio_listener));
    VOXEL_CHECK(subsystems.has_gizmo(component_keys::audio_zone));
    VOXEL_CHECK(subsystems.has_gizmo(component_keys::point_light));
    VOXEL_CHECK(!subsystems.has_gizmo("game.nothing"));
    VOXEL_CHECK(has_panel(subsystems, "audio_resource"));
    for (const std::unique_ptr<PanelContribution>& panel :
         subsystems.panels()) {
        VOXEL_CHECK(!panel->title().empty());
        VOXEL_CHECK(panel->visible() != nullptr);
    }
    subsystems.project_changed();
    subsystems.document_closed();
    VOXEL_CHECK(!audio_preview().playing());
    audio_preview().set_muted(true);
    VOXEL_CHECK(audio_preview().muted());
    audio_preview().set_muted(false);
    audio_preview().set_ducked(true);
    VOXEL_CHECK(audio_preview().ducked());
    audio_preview().set_ducked(false);
    audio_preview().update(0.016F);

    VOXEL_CHECK(entry_kind_of("audio/step.wav") == EntryKind::Audio);
    VOXEL_CHECK(entry_kind_of("audio/steps.audio") == EntryKind::AudioResource);
    VOXEL_CHECK(is_audio_entry(EntryKind::Audio));
    VOXEL_CHECK(is_audio_entry(EntryKind::AudioResource));
    VOXEL_CHECK(!is_audio_entry(EntryKind::Vox));
    VOXEL_CHECK(is_placeable_entry(EntryKind::AudioResource));
    VOXEL_CHECK(!is_document_entry(EntryKind::AudioResource));

    open_audio_resource("audio/steps.audio");
    VOXEL_CHECK(requested_audio_resource() == "audio/steps.audio");
    open_audio_resource({});

    const std::filesystem::path root = scratch("project");
    std::error_code failed;
    std::filesystem::create_directories(root / "audio", failed);
    AudioResourceAsset resource;
    AudioResourceEntry entry;
    entry.id = generate_guid();
    resource.entries.push_back(entry);
    const Guid identity =
        save_audio_resource(resource, root / "audio" / "steps.audio");
    VOXEL_CHECK(identity.valid());

    AssetLibrary assets{root};
    VOXEL_CHECK(assets.index().id_for("audio/steps.audio") == identity);

    Document document = scene_document();
    std::string error;
    const Guid added = instantiate_asset(document, registry(), assets,
                                         "audio/steps.audio", Guid{}, error);
    VOXEL_CHECK(added.valid());
    VOXEL_CHECK(error.empty());
    const EntityRecord* created = find_entity(document.content(), added);
    VOXEL_CHECK(created != nullptr);
    if (created != nullptr) {
        const ComponentRecord* component =
            created->find_component(component_keys::audio_source);
        VOXEL_CHECK(component != nullptr);
        if (component != nullptr) {
            VOXEL_CHECK(property_asset(*component, "resource").asset ==
                        identity);
        }
    }

    const ProjectResult made = create_document_asset(
        root / "audio" / "made.audio", DocumentAssetKind::AudioResource);
    VOXEL_CHECK(made.ok);
    VOXEL_CHECK(std::filesystem::exists(root / "audio" / "made.audio", failed));
    VOXEL_CHECK(
        std::filesystem::exists(root / "audio" / "made.audio.meta", failed));

    std::filesystem::remove_all(root, failed);
}

} // namespace voxel::editor::test
