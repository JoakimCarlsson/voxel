#include "document/history.hpp"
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

} // namespace

void test_history() {
    const TwoEntities made = two_entities();
    DocumentState state{made.content, SceneSettings{}};
    const EntityRecord original = *find_entity(state.content, made.parent);
    History history;

    VOXEL_CHECK(!history.can_undo());
    VOXEL_CHECK(!history.can_redo());
    VOXEL_CHECK(history.saved());

    const HistoryStep first =
        history.push(state, std::make_unique<SetEntityCommand>(
                                original, renamed(original, "Renamed"),
                                "Rename", DocumentChange::Node));
    VOXEL_CHECK(first.applied);
    VOXEL_CHECK(first.change == DocumentChange::Node);
    VOXEL_CHECK(first.node == made.parent);
    VOXEL_CHECK(find_entity(state.content, made.parent)->name == "Renamed");
    VOXEL_CHECK(history.can_undo());
    VOXEL_CHECK(!history.can_redo());
    VOXEL_CHECK(!history.saved());
    VOXEL_CHECK(history.undo_name() == "Rename");

    VOXEL_CHECK(history.undo(state).applied);
    VOXEL_CHECK(find_entity(state.content, made.parent)->name == "Parent");
    VOXEL_CHECK(history.can_redo());
    VOXEL_CHECK(history.saved());

    VOXEL_CHECK(history.redo(state).applied);
    VOXEL_CHECK(find_entity(state.content, made.parent)->name == "Renamed");
    history.mark_saved();
    VOXEL_CHECK(history.saved());

    VOXEL_CHECK(history.undo(state).applied);
    VOXEL_CHECK(!history.saved());

    static_cast<void>(
        history.push(state, std::make_unique<SetEntityCommand>(
                                original, renamed(original, "Other"),
                                "Rename again", DocumentChange::Node)));
    VOXEL_CHECK(!history.can_redo());
    VOXEL_CHECK(history.depth() == 1);

    VOXEL_CHECK(!history.push(state, nullptr).applied);
    history.clear();
    VOXEL_CHECK(!history.can_undo());
    VOXEL_CHECK(!history.can_redo());
    VOXEL_CHECK(history.saved());
    VOXEL_CHECK(!history.undo(state).applied);
    VOXEL_CHECK(!history.redo(state).applied);
}

} // namespace voxel::editor::test
