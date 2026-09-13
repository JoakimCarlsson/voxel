#include "document/history.hpp"
#include "document/prefab_edit.hpp"
#include "tests/check.hpp"

#include <memory>

namespace voxel::editor::test {
namespace {

[[nodiscard]] Prefab one_node() {
    Prefab prefab;
    static_cast<void>(prefab.add_node(PrefabNode{.name = "a"}));
    return prefab;
}

[[nodiscard]] PrefabNode renamed(std::string name) {
    return PrefabNode{.name = std::move(name)};
}

} // namespace

void test_history() {
    Prefab prefab = one_node();
    History history;

    VOXEL_CHECK(!history.can_undo());
    VOXEL_CHECK(!history.can_redo());
    VOXEL_CHECK(history.saved());

    const HistoryStep first = history.push(
        prefab,
        std::make_unique<SetNodeCommand>(0, renamed("a"), renamed("b"),
                                         "Rename", DocumentChange::Node));
    VOXEL_CHECK(first.applied);
    VOXEL_CHECK(first.change == DocumentChange::Node);
    VOXEL_CHECK(prefab.nodes()[0].name == "b");
    VOXEL_CHECK(history.can_undo());
    VOXEL_CHECK(!history.can_redo());
    VOXEL_CHECK(!history.saved());
    VOXEL_CHECK(history.undo_name() == "Rename");

    history.mark_saved();
    VOXEL_CHECK(history.saved());

    static_cast<void>(history.push(
        prefab, std::make_unique<SetNodeCommand>(0, renamed("b"), renamed("c"),
                                                 "Rename again",
                                                 DocumentChange::Node)));
    VOXEL_CHECK(!history.saved());
    VOXEL_CHECK(prefab.nodes()[0].name == "c");

    static_cast<void>(history.undo(prefab));
    VOXEL_CHECK(prefab.nodes()[0].name == "b");
    VOXEL_CHECK(history.saved());
    VOXEL_CHECK(history.can_redo());
    VOXEL_CHECK(history.redo_name() == "Rename again");

    static_cast<void>(history.redo(prefab));
    VOXEL_CHECK(prefab.nodes()[0].name == "c");
    VOXEL_CHECK(!history.saved());

    static_cast<void>(history.undo(prefab));
    static_cast<void>(history.undo(prefab));
    VOXEL_CHECK(prefab.nodes()[0].name == "a");
    VOXEL_CHECK(!history.saved());
    VOXEL_CHECK(!history.can_undo());

    static_cast<void>(history.push(
        prefab,
        std::make_unique<SetNodeCommand>(0, renamed("a"), renamed("z"),
                                         "Branch", DocumentChange::Node)));
    VOXEL_CHECK(!history.can_redo());
    VOXEL_CHECK(!history.saved());
    VOXEL_CHECK(history.depth() == 1);

    Prefab structural = one_node();
    History structural_history;
    static_cast<void>(structural_history.push(
        structural,
        std::make_unique<AddNodeCommand>(PrefabNode{.name = "b"}, 0, "Add")));
    VOXEL_CHECK(structural.nodes().size() == 2);
    VOXEL_CHECK(structural.nodes()[1].parent == 0);
    static_cast<void>(structural_history.undo(structural));
    VOXEL_CHECK(structural.nodes().size() == 1);
    static_cast<void>(structural_history.redo(structural));
    VOXEL_CHECK(structural.nodes().size() == 2);

    static_cast<void>(structural_history.push(
        structural, std::make_unique<RemoveNodeCommand>(0, "Delete")));
    VOXEL_CHECK(structural.nodes().empty());
    static_cast<void>(structural_history.undo(structural));
    VOXEL_CHECK(structural.nodes().size() == 2);

    structural_history.clear();
    VOXEL_CHECK(!structural_history.can_undo());
    VOXEL_CHECK(structural_history.saved());
}

} // namespace voxel::editor::test
