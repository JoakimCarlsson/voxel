#include "document/document.hpp"
#include "document/prefab_edit.hpp"
#include "tests/check.hpp"

#include <memory>

namespace voxel::editor::test {

void test_document() {
    Prefab prefab;
    static_cast<void>(prefab.add_node(PrefabNode{.name = "root"}));

    Document document{"scenes/level.prefab", prefab};
    VOXEL_CHECK(document.title() == "level.prefab");
    VOXEL_CHECK(document.tab_label() == "level.prefab");
    VOXEL_CHECK(!document.modified());
    VOXEL_CHECK(document.take_change() == DocumentChange::None);

    document.apply(std::make_unique<AddNodeCommand>(PrefabNode{.name = "child"},
                                                    0, "Add"));
    VOXEL_CHECK(document.modified());
    VOXEL_CHECK(document.tab_label() == "level.prefab *");
    VOXEL_CHECK(document.prefab().nodes().size() == 2);
    VOXEL_CHECK(document.take_change() == DocumentChange::Structure);
    VOXEL_CHECK(document.take_change() == DocumentChange::None);

    document.selection().set(1);
    document.mark_saved();
    VOXEL_CHECK(!document.modified());

    PrefabNode moved = document.prefab().nodes()[1];
    moved.transform.origin = Vec3{1.0F, 2.0F, 3.0F};
    document.preview_node(1, moved);
    VOXEL_CHECK(approx(document.prefab().nodes()[1].transform.origin,
                       Vec3{1.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(document.take_change() == DocumentChange::Node);
    VOXEL_CHECK(document.take_focus_node() == 1);
    VOXEL_CHECK(document.take_focus_node() == -1);
    VOXEL_CHECK(!document.modified());

    document.apply(std::make_unique<RemoveNodeCommand>(1, "Delete"));
    VOXEL_CHECK(document.prefab().nodes().size() == 1);
    VOXEL_CHECK(document.selection().empty());

    document.undo();
    VOXEL_CHECK(document.prefab().nodes().size() == 2);
    document.redo();
    VOXEL_CHECK(document.prefab().nodes().size() == 1);

    Document empty;
    VOXEL_CHECK(empty.title() == "Untitled");
    VOXEL_CHECK(!empty.modified());
    empty.set_path("a/b.prefab");
    VOXEL_CHECK(empty.title() == "b.prefab");
}

} // namespace voxel::editor::test
