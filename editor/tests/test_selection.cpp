#include "document/selection.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

namespace voxel::editor::test {

void test_selection() {
    const TwoEntities made = two_entities();
    const Guid missing = generate_guid();

    Selection selection;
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

    selection.retain_valid(made.content);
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
    selection.retain_valid(EntityDocument{});
    VOXEL_CHECK(selection.empty());
    VOXEL_CHECK(!selection.primary().valid());
}

} // namespace voxel::editor::test
