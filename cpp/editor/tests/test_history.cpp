#include "app/authoring.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <memory>
#include <utility>

namespace voxel::editor::test {
namespace {

[[nodiscard]] EntityRecord renamed(const EntityRecord& source,
                                   std::string name) {
    EntityRecord copy = source;
    copy.name = std::move(name);
    return copy;
}

[[nodiscard]] std::string_view name_of(const Document& document, Guid node) {
    return find_entity(document.content(), node)->name;
}

} // namespace

void test_history() {
    const TwoEntities made = two_entities();
    SceneAsset asset;
    asset.content = made.content;
    Document document = Document::scene("history.scene", std::move(asset));
    const EntityRecord original = *find_entity(document.content(), made.parent);

    VOXEL_CHECK(!document.history().can_undo());
    VOXEL_CHECK(!document.history().can_redo());
    VOXEL_CHECK(document.history().saved());

    document.apply(std::make_unique<SetEntityCommand>(
        original, renamed(original, "Renamed"), "Rename",
        DocumentChange::Node));
    VOXEL_CHECK(document.take_change() == DocumentChange::Node);
    VOXEL_CHECK(document.take_focus() == made.parent);
    VOXEL_CHECK(name_of(document, made.parent) == "Renamed");
    VOXEL_CHECK(document.history().can_undo());
    VOXEL_CHECK(!document.history().can_redo());
    VOXEL_CHECK(!document.history().saved());
    VOXEL_CHECK(document.history().undo_name() == "Rename");

    document.undo();
    VOXEL_CHECK(name_of(document, made.parent) == "Parent");
    VOXEL_CHECK(document.history().can_redo());
    VOXEL_CHECK(document.history().saved());
    VOXEL_CHECK(document.history().redo_name() == "Rename");

    document.redo();
    VOXEL_CHECK(name_of(document, made.parent) == "Renamed");
    document.mark_saved();
    VOXEL_CHECK(document.history().saved());

    document.undo();
    VOXEL_CHECK(!document.history().saved());

    document.apply(std::make_unique<SetEntityCommand>(
        original, renamed(original, "Other"), "Rename again",
        DocumentChange::Node));
    VOXEL_CHECK(!document.history().can_redo());
    VOXEL_CHECK(document.history().depth() == 1);

    document.apply(nullptr);
    VOXEL_CHECK(document.history().depth() == 1);

    document.undo();
    VOXEL_CHECK(!document.history().can_undo());
    VOXEL_CHECK(document.history().depth() == 0);
    document.undo();
    VOXEL_CHECK(document.history().depth() == 0);
    VOXEL_CHECK(name_of(document, made.parent) == "Parent");
    document.redo();
    document.redo();
    VOXEL_CHECK(!document.history().can_redo());
    VOXEL_CHECK(name_of(document, made.parent) == "Other");
}

} // namespace voxel::editor::test
