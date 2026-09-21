#include "app/authoring.hpp"
#include "app/subsystem.hpp"
#include "subsystems/animation/animation_timeline.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <filesystem>
#include <memory>
#include <string>
#include <system_error>
#include <voxel/animation_clip.hpp>
#include <voxel/asset_library.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::editor::test {
namespace {

[[nodiscard]] std::filesystem::path scratch(const char* name) {
    std::error_code failed;
    const std::filesystem::path directory =
        std::filesystem::temp_directory_path(failed) / "voxel_editor_animation";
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

void test_animation_editor() {
    SubsystemRegistry subsystems;
    register_builtin_subsystems(subsystems);
    VOXEL_CHECK(subsystems.inspector(component_keys::animation_player) !=
                nullptr);
    VOXEL_CHECK(has_panel(subsystems, "animation"));

    VOXEL_CHECK(entry_kind_of("anims/swing.anim") == EntryKind::Animation);
    VOXEL_CHECK(!is_document_entry(EntryKind::Animation));

    open_animation_clip("anims/swing.anim");
    VOXEL_CHECK(requested_animation_clip() == "anims/swing.anim");
    open_animation_clip({});

    const std::filesystem::path root = scratch("project");
    std::error_code failed;
    std::filesystem::remove_all(root, failed);
    std::filesystem::create_directories(root / "anims", failed);
    const ProjectResult made = create_document_asset(
        root / "anims" / "swing.anim", DocumentAssetKind::Animation);
    VOXEL_CHECK(made.ok);
    VOXEL_CHECK(
        std::filesystem::exists(root / "anims" / "swing.anim.meta", failed));

    AnimationClipAsset clip =
        load_animation_clip(root / "anims" / "swing.anim");
    VOXEL_CHECK(clip.name == "swing");
    AnimationTrack track;
    track.kind = AnimationTrackKind::Position;
    track.target = "head";
    static_cast<void>(
        set_animation_key(track, AnimationKey{0.0F, Vec3{0.0F, 0.0F, 0.0F}}));
    static_cast<void>(
        set_animation_key(track, AnimationKey{1.0F, Vec3{0.0F, 1.0F, 0.0F}}));
    clip.tracks.push_back(track);
    const Guid identity =
        save_animation_clip(clip, root / "anims" / "swing.anim");
    VOXEL_CHECK(identity.valid());

    AssetLibrary assets{root};
    VOXEL_CHECK(assets.index().id_for("anims/swing.anim") == identity);
    VOXEL_CHECK(assets.animation_clip("anims/swing.anim").tracks.size() == 1);
    VOXEL_CHECK(assets.animation_clip("anims/swing.anim").name == "swing");

    std::filesystem::remove_all(root, failed);
}

} // namespace voxel::editor::test
