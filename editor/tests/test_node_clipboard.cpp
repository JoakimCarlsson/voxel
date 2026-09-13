#include "document/command.hpp"
#include "document/document.hpp"
#include "document/prefab_edit.hpp"
#include "tests/check.hpp"

#include <array>
#include <memory>
#include <string>

namespace voxel::editor::test {
namespace {

[[nodiscard]] std::int32_t add(Prefab& prefab, std::string name,
                               std::int32_t parent) {
    PrefabNode node;
    node.name = std::move(name);
    node.parent = parent;
    return prefab.add_node(std::move(node));
}

[[nodiscard]] Prefab sample() {
    Prefab prefab;
    const std::int32_t root = add(prefab, "root", -1);
    const std::int32_t child = add(prefab, "child", root);
    static_cast<void>(add(prefab, "grandchild", child));
    static_cast<void>(add(prefab, "sibling", -1));
    return prefab;
}

} // namespace

void test_node_clipboard() {
    const Prefab prefab = sample();

    VOXEL_CHECK(tree_order(prefab).size() == 4);
    VOXEL_CHECK(tree_order(prefab).front() == 0);

    const std::array<std::int32_t, 3> nested{0, 1, 2};
    VOXEL_CHECK(selection_roots(prefab, nested).size() == 1);
    VOXEL_CHECK(selection_roots(prefab, nested).front() == 0);

    const std::array<std::int32_t, 2> apart{3, 1};
    const std::vector<std::int32_t> roots = selection_roots(prefab, apart);
    VOXEL_CHECK(roots.size() == 2);
    VOXEL_CHECK(roots[0] == 1);
    VOXEL_CHECK(roots[1] == 3);

    const Prefab pruned = removed_nodes(prefab, apart);
    VOXEL_CHECK(pruned.nodes().size() == 1);
    VOXEL_CHECK(pruned.find("root") == 0);

    const std::array<std::int32_t, 1> one{1};
    const Prefab fragment = extracted_nodes(prefab, one);
    VOXEL_CHECK(fragment.nodes().size() == 2);
    VOXEL_CHECK(fragment.nodes()[0].parent == -1);
    VOXEL_CHECK(fragment.nodes()[1].parent == 0);
    VOXEL_CHECK(fragment.nodes()[0].name == "child");

    Prefab pasted = prefab;
    const std::vector<std::int32_t> added =
        inserted_prefab(pasted, fragment, 3);
    VOXEL_CHECK(added.size() == 2);
    VOXEL_CHECK(pasted.nodes().size() == 6);
    VOXEL_CHECK(pasted.nodes()[static_cast<std::size_t>(added[0])].parent == 3);
    VOXEL_CHECK(pasted.nodes()[static_cast<std::size_t>(added[1])].parent ==
                added[0]);
    VOXEL_CHECK(pasted.nodes()[static_cast<std::size_t>(added[0])].name !=
                "child");

    const Prefab into_root = [&fragment, &prefab] {
        Prefab copy = prefab;
        static_cast<void>(inserted_prefab(copy, fragment, -1));
        return copy;
    }();
    VOXEL_CHECK(into_root.nodes().back().parent ==
                static_cast<std::int32_t>(into_root.nodes().size()) - 2);

    Document document{{}, prefab};
    document.apply(std::make_unique<ReplacePrefabCommand>(pasted, "Paste"));
    VOXEL_CHECK(document.prefab().nodes().size() == 6);
    document.undo();
    VOXEL_CHECK(document.prefab().nodes().size() == 4);
    document.redo();
    VOXEL_CHECK(document.prefab().nodes().size() == 6);
    VOXEL_CHECK(document.prefab() == pasted);
}

} // namespace voxel::editor::test
