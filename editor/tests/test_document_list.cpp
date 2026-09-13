#include "document/document_list.hpp"
#include "tests/check.hpp"

#include <memory>

namespace voxel::editor::test {

void test_document_list() {
    DocumentList documents;
    VOXEL_CHECK(documents.empty());
    VOXEL_CHECK(documents.current() == nullptr);

    const std::size_t first = documents.open("a.prefab", Prefab{});
    VOXEL_CHECK(first == 0);
    VOXEL_CHECK(documents.size() == 1);
    VOXEL_CHECK(documents.current_index() == 0);

    const std::size_t second = documents.open("b.prefab", Prefab{});
    VOXEL_CHECK(second == 1);
    VOXEL_CHECK(documents.current_index() == 1);

    VOXEL_CHECK(documents.open("a.prefab", Prefab{}) == 0);
    VOXEL_CHECK(documents.size() == 2);
    VOXEL_CHECK(documents.current_index() == 0);

    VOXEL_CHECK(documents.find("b.prefab") == 1);
    VOXEL_CHECK(documents.find("missing.prefab") == DocumentList::not_found);
    VOXEL_CHECK(documents.find("") == DocumentList::not_found);

    VOXEL_CHECK(!documents.any_modified());
    documents.at(1).apply(
        std::make_unique<AddNodeCommand>(PrefabNode{.name = "n"}, -1, "Add"));
    VOXEL_CHECK(documents.any_modified());

    const std::size_t created = documents.create();
    VOXEL_CHECK(created == 2);
    VOXEL_CHECK(documents.current()->path().empty());

    documents.set_current(99);
    VOXEL_CHECK(documents.current_index() == 2);

    documents.close(2);
    VOXEL_CHECK(documents.size() == 2);
    VOXEL_CHECK(documents.current_index() == 1);

    documents.close(0);
    documents.close(0);
    VOXEL_CHECK(documents.empty());
    VOXEL_CHECK(documents.current() == nullptr);
    documents.close(0);
}

} // namespace voxel::editor::test
