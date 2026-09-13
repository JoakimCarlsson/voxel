#include "document/selection.hpp"
#include "tests/check.hpp"

namespace voxel::editor::test {

void test_selection() {
    Selection selection;
    VOXEL_CHECK(selection.empty());
    VOXEL_CHECK(selection.primary() == -1);

    selection.set(3);
    VOXEL_CHECK(!selection.empty());
    VOXEL_CHECK(selection.primary() == 3);
    VOXEL_CHECK(selection.contains(3));
    VOXEL_CHECK(selection.nodes().size() == 1);

    selection.add(5);
    VOXEL_CHECK(selection.nodes().size() == 2);
    VOXEL_CHECK(selection.primary() == 5);

    selection.add(5);
    VOXEL_CHECK(selection.nodes().size() == 2);

    selection.toggle(5);
    VOXEL_CHECK(!selection.contains(5));
    VOXEL_CHECK(selection.primary() == 3);

    selection.toggle(7);
    VOXEL_CHECK(selection.contains(7));

    selection.retain_valid(5);
    VOXEL_CHECK(!selection.contains(7));
    VOXEL_CHECK(selection.contains(3));
    VOXEL_CHECK(selection.primary() == 3);

    selection.set(-1);
    VOXEL_CHECK(selection.empty());
    VOXEL_CHECK(selection.primary() == -1);

    selection.set(2);
    selection.clear();
    VOXEL_CHECK(selection.empty());

    selection.add(1);
    selection.retain_valid(0);
    VOXEL_CHECK(selection.empty());
    VOXEL_CHECK(selection.primary() == -1);
}

} // namespace voxel::editor::test
