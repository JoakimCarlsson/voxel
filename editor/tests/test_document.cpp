#include "document/document.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <memory>
#include <utility>

namespace voxel::editor::test {

void test_document() {
    const TwoEntities made = two_entities();
    SceneAsset asset;
    asset.content = made.content;
    Document document = Document::scene("scenes/level.scene", asset);

    VOXEL_CHECK(document.kind() == DocumentKind::Scene);
    VOXEL_CHECK(document.title() == "level.scene");
    VOXEL_CHECK(document.tab_label() == "level.scene");
    VOXEL_CHECK(!document.modified());
    VOXEL_CHECK(document.take_change() == DocumentChange::None);

    DocumentState next = document.state();
    EntityRecord added = make_entity("Added");
    const Guid added_id = added.id;
    next.content.entities.push_back(std::move(added));
    document.apply(std::make_unique<ReplaceStateCommand>(std::move(next), "Add",
                                                         added_id));
    VOXEL_CHECK(document.modified());
    VOXEL_CHECK(document.tab_label() == "level.scene *");
    VOXEL_CHECK(document.content().entities.size() == 3);
    VOXEL_CHECK(document.take_change() == DocumentChange::Structure);
    VOXEL_CHECK(document.take_change() == DocumentChange::None);
    VOXEL_CHECK(document.take_focus() == added_id);
    VOXEL_CHECK(!document.take_focus().valid());

    document.selection().set(made.child);
    document.mark_saved();
    VOXEL_CHECK(!document.modified());

    EntityRecord moved = *find_entity(document.content(), made.child);
    moved.transform.origin = Vec3{1.0F, 2.0F, 3.0F};
    document.preview_entity(made.child, moved);
    VOXEL_CHECK(
        approx(find_entity(document.content(), made.child)->transform.origin,
               Vec3{1.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(document.take_change() == DocumentChange::Node);
    VOXEL_CHECK(document.take_focus() == made.child);
    VOXEL_CHECK(!document.modified());

    DocumentState removed = document.state();
    const std::array<Guid, 1> doomed{made.child};
    removed.content = removed_nodes(removed.content, doomed);
    document.apply(
        std::make_unique<ReplaceStateCommand>(std::move(removed), "Delete"));
    VOXEL_CHECK(document.content().entities.size() == 2);
    VOXEL_CHECK(document.selection().empty());

    document.undo();
    VOXEL_CHECK(document.content().entities.size() == 3);
    document.redo();
    VOXEL_CHECK(document.content().entities.size() == 2);

    SceneSettings settings = document.settings();
    settings.environment.exposure = 3.0F;
    document.apply(std::make_unique<SetSettingsCommand>(settings, "Settings"));
    VOXEL_CHECK(approx(document.settings().environment.exposure, 3.0F));
    document.undo();
    VOXEL_CHECK(approx(document.settings().environment.exposure, 1.0F));

    Document empty;
    VOXEL_CHECK(empty.title() == "Untitled Scene");
    VOXEL_CHECK(!empty.modified());
    empty.set_path("a/b.scene");
    VOXEL_CHECK(empty.title() == "b.scene");

    PrefabAsset prefab;
    prefab.content = made.content;
    const Document reusable = Document::prefab("props/door.prefab", prefab);
    VOXEL_CHECK(reusable.kind() == DocumentKind::Prefab);
    VOXEL_CHECK(reusable.as_prefab().content == made.content);
    VOXEL_CHECK(reusable.title() == "door.prefab");
}

} // namespace voxel::editor::test
