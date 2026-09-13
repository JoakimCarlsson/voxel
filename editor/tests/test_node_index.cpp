#include "preview/node_index.hpp"
#include "tests/check.hpp"

#include <filesystem>

namespace voxel::editor::test {
namespace {

[[nodiscard]] EntityHandle handle(std::uint32_t index) noexcept {
    return EntityHandle{index, 1};
}

[[nodiscard]] Prefab nested() {
    Prefab prefab;
    static_cast<void>(prefab.add_node(PrefabNode{.name = "inner_a"}));
    static_cast<void>(prefab.add_node(PrefabNode{.name = "inner_b"}));
    return prefab;
}

[[nodiscard]] Prefab outer() {
    Prefab prefab;
    static_cast<void>(prefab.add_node(PrefabNode{.name = "first"}));
    PrefabNode instance;
    instance.name = "nested";
    instance.kind = PrefabNodeKind::Instance;
    instance.instance = "nested.prefab";
    static_cast<void>(prefab.add_node(std::move(instance)));
    static_cast<void>(prefab.add_node(PrefabNode{.name = "last"}));
    return prefab;
}

} // namespace

void test_node_index() {
    AssetLibrary assets{std::filesystem::current_path()};
    assets.add_prefab("nested.prefab", nested());

    const Prefab prefab = outer();
    VOXEL_CHECK(instantiated_node_count(assets, nested()) == 2);
    VOXEL_CHECK(instantiated_node_count(assets, prefab) == 5);

    const std::vector<EntityHandle> instance_entities{
        handle(100), handle(1), handle(2), handle(3), handle(4), handle(5)};
    const std::vector<EntityHandle> mapped =
        map_prefab_nodes(assets, prefab, instance_entities);

    VOXEL_CHECK(mapped.size() == 3);
    VOXEL_CHECK(mapped[0] == handle(1));
    VOXEL_CHECK(mapped[1] == handle(2));
    VOXEL_CHECK(mapped[2] == handle(5));

    const std::vector<EntityHandle> truncated{handle(100), handle(1)};
    const std::vector<EntityHandle> partial =
        map_prefab_nodes(assets, prefab, truncated);
    VOXEL_CHECK(partial.size() == 3);
    VOXEL_CHECK(partial[0] == handle(1));
    VOXEL_CHECK(!partial[1].valid());

    Prefab missing;
    PrefabNode instance;
    instance.kind = PrefabNodeKind::Instance;
    instance.instance = "absent.prefab";
    static_cast<void>(missing.add_node(std::move(instance)));
    VOXEL_CHECK(instantiated_node_count(assets, missing) == 1);
}

} // namespace voxel::editor::test
