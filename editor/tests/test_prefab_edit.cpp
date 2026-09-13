#include "document/prefab_edit.hpp"
#include "tests/check.hpp"

#include <string>

namespace voxel::editor::test {
namespace {

[[nodiscard]] std::int32_t add(Prefab& prefab, std::string name,
                               std::int32_t parent, Vec3 origin = {}) {
    PrefabNode node;
    node.name = std::move(name);
    node.parent = parent;
    node.transform.origin = origin;
    return prefab.add_node(std::move(node));
}

[[nodiscard]] Prefab sample() {
    Prefab prefab;
    const std::int32_t root = add(prefab, "root", -1, Vec3{1.0F, 0.0F, 0.0F});
    const std::int32_t child =
        add(prefab, "child", root, Vec3{0.0F, 2.0F, 0.0F});
    static_cast<void>(add(prefab, "grandchild", child, Vec3{0.0F, 0.0F, 3.0F}));
    static_cast<void>(add(prefab, "sibling", root, Vec3{0.0F, 0.0F, 0.0F}));
    return prefab;
}

} // namespace

void test_prefab_edit() {
    const Prefab prefab = sample();

    VOXEL_CHECK(is_valid_node(prefab, 0));
    VOXEL_CHECK(!is_valid_node(prefab, 4));
    VOXEL_CHECK(!is_valid_node(prefab, -1));

    VOXEL_CHECK(child_nodes(prefab, 0).size() == 2);
    VOXEL_CHECK(child_nodes(prefab, 1).size() == 1);
    VOXEL_CHECK(child_nodes(prefab, -1).size() == 1);

    VOXEL_CHECK(subtree_nodes(prefab, 1).size() == 2);
    VOXEL_CHECK(subtree_nodes(prefab, 0).size() == 4);

    VOXEL_CHECK(is_ancestor(prefab, 0, 2));
    VOXEL_CHECK(!is_ancestor(prefab, 2, 0));
    VOXEL_CHECK(node_depth(prefab, 2) == 2);

    VOXEL_CHECK(
        approx(global_transform(prefab, 2).origin, Vec3{1.0F, 2.0F, 3.0F}));

    const Prefab without_child = removed_node(prefab, 1);
    VOXEL_CHECK(without_child.nodes().size() == 2);
    VOXEL_CHECK(without_child.find("grandchild") < 0);
    VOXEL_CHECK(without_child.find("sibling") == 1);
    VOXEL_CHECK(without_child.nodes()[1].parent == 0);

    const Prefab moved = reparented_node(prefab, 1, 3);
    VOXEL_CHECK(moved.nodes().size() == prefab.nodes().size());
    const std::int32_t moved_child = moved.find("child");
    VOXEL_CHECK(moved_child >= 0);
    VOXEL_CHECK(moved.nodes()[static_cast<std::size_t>(moved_child)].parent ==
                moved.find("sibling"));
    for (std::size_t index = 0; index < moved.nodes().size(); ++index) {
        VOXEL_CHECK(moved.nodes()[index].parent <
                    static_cast<std::int32_t>(index));
    }
    VOXEL_CHECK(approx(global_transform(moved, moved.find("grandchild")).origin,
                       Vec3{1.0F, 2.0F, 3.0F}));

    VOXEL_CHECK(reparented_node(prefab, 0, 2).nodes()[0].name == "root");

    Prefab growing = sample();
    const std::int32_t appended =
        appended_node(growing, PrefabNode{.name = "child"}, 0);
    VOXEL_CHECK(appended == 4);
    VOXEL_CHECK(growing.nodes()[4].name == "child 2");
    VOXEL_CHECK(growing.nodes()[4].parent == 0);

    VOXEL_CHECK(unique_node_name(prefab, "root") == "root 2");
    VOXEL_CHECK(unique_node_name(prefab, "fresh") == "fresh");
    VOXEL_CHECK(unique_node_name(prefab, "") == "Node");
}

} // namespace voxel::editor::test
