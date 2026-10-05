#include "app/authoring.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <memory>
#include <utility>

namespace voxel::editor::test {

void test_selection() {
    const TwoEntities made = two_entities();
    const Guid missing = generate_guid();
    SceneAsset asset;
    asset.content = made.content;
    Document document = Document::scene("selection.scene", std::move(asset));
    Selection& selection = document.selection();
    VOXEL_CHECK(selection.empty());
    VOXEL_CHECK(!selection.primary().valid());

    selection.set(made.parent);
    VOXEL_CHECK(!selection.empty());
    VOXEL_CHECK(selection.primary() == made.parent);
    VOXEL_CHECK(selection.contains(made.parent));
    VOXEL_CHECK(selection.nodes().size() == 1);

    selection.add(made.child);
    VOXEL_CHECK(selection.nodes().size() == 2);
    VOXEL_CHECK(selection.primary() == made.child);

    selection.add(made.child);
    VOXEL_CHECK(selection.nodes().size() == 2);

    selection.toggle(made.child);
    VOXEL_CHECK(!selection.contains(made.child));
    VOXEL_CHECK(selection.primary() == made.parent);

    selection.toggle(missing);
    VOXEL_CHECK(selection.contains(missing));

    const EntityRecord original = *find_entity(document.content(), made.parent);
    EntityRecord renamed = original;
    renamed.name = "Renamed";
    document.apply(std::make_unique<SetEntityCommand>(
        original, renamed, "Rename", DocumentChange::Node));
    VOXEL_CHECK(!selection.contains(missing));
    VOXEL_CHECK(selection.contains(made.parent));
    VOXEL_CHECK(selection.primary() == made.parent);

    selection.set(Guid{});
    VOXEL_CHECK(selection.empty());
    VOXEL_CHECK(!selection.primary().valid());

    selection.set(made.parent);
    selection.clear();
    VOXEL_CHECK(selection.empty());

    selection.add(missing);
    document.apply(
        std::make_unique<ReplaceStateCommand>(DocumentState{}, "Clear"));
    VOXEL_CHECK(selection.empty());
    VOXEL_CHECK(!selection.primary().valid());
}

} // namespace voxel::editor::test
