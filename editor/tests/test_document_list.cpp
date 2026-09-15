#include "document/document_list.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <memory>
#include <utility>

namespace voxel::editor::test {

void test_document_list() {
    DocumentList documents;
    VOXEL_CHECK(documents.empty());
    VOXEL_CHECK(documents.current() == nullptr);

    const std::size_t first =
        documents.add(Document::scene("a.scene", SceneAsset{}));
    VOXEL_CHECK(first == 0);
    VOXEL_CHECK(documents.size() == 1);
    VOXEL_CHECK(documents.current_index() == 0);

    const std::size_t second =
        documents.add(Document::prefab("b.prefab", PrefabAsset{}));
    VOXEL_CHECK(second == 1);
    VOXEL_CHECK(documents.current_index() == 1);
    VOXEL_CHECK(documents.at(1).kind() == DocumentKind::Prefab);

    VOXEL_CHECK(documents.find("b.prefab") == 1);
    VOXEL_CHECK(documents.find("missing.scene") == DocumentList::not_found);

    VOXEL_CHECK(!documents.any_modified());
    DocumentState next = documents.at(1).state();
    next.content.entities.push_back(make_entity("Added"));
    documents.at(1).apply(
        std::make_unique<ReplaceStateCommand>(std::move(next), "Add"));
    VOXEL_CHECK(documents.any_modified());

    const std::size_t created = documents.create(DocumentKind::Scene);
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
