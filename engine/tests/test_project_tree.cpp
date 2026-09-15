#include "assets/change_coalescer.hpp"
#include "tests/check.hpp"

#include <algorithm>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <string>
#include <system_error>
#include <thread>
#include <vector>
#include <voxel/asset_meta.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::test {
namespace {

using Clock = ChangeCoalescer::Clock;

[[nodiscard]] std::filesystem::path scratch_root() {
    std::error_code failure;
    const std::filesystem::path root =
        std::filesystem::temp_directory_path(failure) / "voxel_tree_test";
    std::filesystem::remove_all(root, failure);
    std::filesystem::create_directories(root, failure);
    return root;
}

void touch(const std::filesystem::path& path, std::string_view text) {
    std::error_code failure;
    std::filesystem::create_directories(path.parent_path(), failure);
    std::ofstream stream{path, std::ios::binary | std::ios::trunc};
    stream.write(text.data(), static_cast<std::streamsize>(text.size()));
}

[[nodiscard]] bool has_file(const ProjectTree& tree,
                            std::string_view relative) {
    return std::ranges::any_of(tree.files(), [relative](const ProjectEntry& e) {
        return e.relative == relative;
    });
}

[[nodiscard]] bool has_folder(const ProjectTree& tree,
                              std::string_view relative) {
    return std::ranges::any_of(
        tree.folders(),
        [relative](const ProjectEntry& e) { return e.relative == relative; });
}

[[nodiscard]] bool mentions(const std::vector<TreeChange>& changes,
                            std::string_view relative) {
    return std::ranges::any_of(changes, [relative](const TreeChange& change) {
        return change.relative == relative;
    });
}

void test_kinds() {
    VOXEL_CHECK(entry_kind_of("a/b.vox") == EntryKind::Vox);
    VOXEL_CHECK(entry_kind_of("a/b.SCENE") == EntryKind::Scene);
    VOXEL_CHECK(entry_kind_of("a/b.prefab") == EntryKind::Prefab);
    VOXEL_CHECK(entry_kind_of("a/b.cpp") == EntryKind::Source);
    VOXEL_CHECK(entry_kind_of("a/b.hpp") == EntryKind::Source);
    VOXEL_CHECK(entry_kind_of("CMakeLists.txt") == EntryKind::Text);
    VOXEL_CHECK(entry_kind_of("a/b.bin") == EntryKind::Other);

    VOXEL_CHECK(is_document_entry(EntryKind::Scene));
    VOXEL_CHECK(is_document_entry(EntryKind::Prefab));
    VOXEL_CHECK(!is_document_entry(EntryKind::Vox));
    VOXEL_CHECK(is_placeable_entry(EntryKind::Vox));
    VOXEL_CHECK(is_editable_entry(EntryKind::Source));
    VOXEL_CHECK(!is_editable_entry(EntryKind::Vox));
}

void test_ignores() {
    VOXEL_CHECK(is_ignored_directory("build"));
    VOXEL_CHECK(is_ignored_directory(".git"));
    VOXEL_CHECK(is_ignored_directory(".voxel-editor"));
    VOXEL_CHECK(!is_ignored_directory("src"));
    VOXEL_CHECK(!is_ignored_directory("scenes"));

    VOXEL_CHECK(is_ignored_relative("build/obj/main.o"));
    VOXEL_CHECK(is_ignored_relative(".git/config"));
    VOXEL_CHECK(is_ignored_relative("src/.cache/x"));
    VOXEL_CHECK(!is_ignored_relative("src/main.cpp"));
    VOXEL_CHECK(!is_ignored_relative("scenes/main.scene"));
}

void test_scan(const std::filesystem::path& root) {
    touch(root / "src" / "main.cpp", "int main() {}\n");
    touch(root / "scenes" / "main.scene", "{}\n");
    touch(root / "scenes" / "main.scene.meta", "{}\n");
    touch(root / "vox" / "crate.vox", "VOX ");
    touch(root / "CMakeLists.txt", "project(x)\n");
    touch(root / "build" / "obj" / "main.o", "junk");
    touch(root / ".git" / "config", "junk");
    touch(root / ".voxel-editor" / "state.ini", "junk");

    ProjectTree tree;
    tree.set_root(root);

    VOXEL_CHECK(has_file(tree, "src/main.cpp"));
    VOXEL_CHECK(has_file(tree, "scenes/main.scene"));
    VOXEL_CHECK(has_file(tree, "vox/crate.vox"));
    VOXEL_CHECK(has_file(tree, "CMakeLists.txt"));
    VOXEL_CHECK(has_folder(tree, "src"));
    VOXEL_CHECK(has_folder(tree, "scenes"));

    VOXEL_CHECK(!has_file(tree, "scenes/main.scene.meta"));
    VOXEL_CHECK(!has_file(tree, "build/obj/main.o"));
    VOXEL_CHECK(!has_folder(tree, "build"));
    VOXEL_CHECK(!has_folder(tree, ".git"));
    VOXEL_CHECK(!has_folder(tree, ".voxel-editor"));

    VOXEL_CHECK(std::ranges::is_sorted(
        tree.files(), [](const ProjectEntry& a, const ProjectEntry& b) {
            return a.relative < b.relative;
        }));
}

void test_operations(const std::filesystem::path& root) {
    std::error_code failure;

    const ProjectResult folder = create_project_folder(root / "prefabs");
    VOXEL_CHECK(folder.ok);
    VOXEL_CHECK(std::filesystem::is_directory(root / "prefabs", failure));
    VOXEL_CHECK(!create_project_folder(root / "prefabs").ok);

    const std::filesystem::path scene = root / "scenes" / "made.scene";
    const ProjectResult made =
        create_document_asset(scene, DocumentAssetKind::Scene);
    VOXEL_CHECK(made.ok);
    VOXEL_CHECK(std::filesystem::exists(scene, failure));
    VOXEL_CHECK(std::filesystem::exists(asset_meta_path(scene), failure));
    VOXEL_CHECK(!create_document_asset(scene, DocumentAssetKind::Scene).ok);

    const std::filesystem::path prefab = root / "prefabs" / "made.prefab";
    VOXEL_CHECK(create_document_asset(prefab, DocumentAssetKind::Prefab).ok);
    VOXEL_CHECK(std::filesystem::exists(asset_meta_path(prefab), failure));

    VOXEL_CHECK(remove_project_entry(scene).ok);
    VOXEL_CHECK(!std::filesystem::exists(scene, failure));
    VOXEL_CHECK(!std::filesystem::exists(asset_meta_path(scene), failure));
    VOXEL_CHECK(!remove_project_entry(scene).ok);

    VOXEL_CHECK(remove_project_entry(root / "prefabs").ok);
    VOXEL_CHECK(!std::filesystem::is_directory(root / "prefabs", failure));
}

void test_coalescer() {
    const Clock::time_point base = Clock::time_point{} + std::chrono::hours{1};
    const Clock::time_point settled = base + change_quiet_window;

    ChangeCoalescer burst;
    VOXEL_CHECK(burst.empty());
    burst.push(RawChange{"a.vox", RawChangeKind::Modified}, base);
    burst.push(RawChange{"a.vox", RawChangeKind::Modified}, base);
    burst.push(RawChange{"a.vox", RawChangeKind::Modified}, base);
    VOXEL_CHECK(!burst.empty());
    VOXEL_CHECK(burst.take_ready(base).empty());
    const std::vector<TreeChange> once = burst.take_ready(settled);
    VOXEL_CHECK(once.size() == 1);
    VOXEL_CHECK(once.front().relative == "a.vox");
    VOXEL_CHECK(once.front().kind == TreeChangeKind::Modified);
    VOXEL_CHECK(burst.empty());

    ChangeCoalescer written;
    written.push(RawChange{"b.vox", RawChangeKind::Created}, base);
    written.push(RawChange{"b.vox", RawChangeKind::Modified}, base);
    const std::vector<TreeChange> created = written.take_ready(settled);
    VOXEL_CHECK(created.size() == 1);
    VOXEL_CHECK(created.front().kind == TreeChangeKind::Created);

    ChangeCoalescer temporary;
    temporary.push(RawChange{"c.tmp", RawChangeKind::Created}, base);
    temporary.push(RawChange{"c.tmp", RawChangeKind::Removed}, base);
    VOXEL_CHECK(temporary.empty());
    VOXEL_CHECK(temporary.take_ready(settled).empty());

    ChangeCoalescer lost;
    lost.push(RawChange{"d.vox", RawChangeKind::Modified}, base);
    lost.push(RawChange{{}, RawChangeKind::Overflow}, base);
    const std::vector<TreeChange> rescan = lost.take_ready(base);
    VOXEL_CHECK(rescan.size() == 1);
    VOXEL_CHECK(rescan.front().kind == TreeChangeKind::Rescanned);
    VOXEL_CHECK(lost.empty());
    VOXEL_CHECK(lost.take_ready(settled).empty());

    ChangeCoalescer partial;
    partial.push(RawChange{"e.vox", RawChangeKind::Modified}, base);
    partial.push(RawChange{"f.vox", RawChangeKind::Modified}, settled);
    const std::vector<TreeChange> first = partial.take_ready(settled);
    VOXEL_CHECK(first.size() == 1);
    VOXEL_CHECK(first.front().relative == "e.vox");
    VOXEL_CHECK(!partial.empty());
}

[[nodiscard]] std::vector<TreeChange> drain_until(ProjectTree& tree,
                                                  std::string_view relative) {
    std::vector<TreeChange> seen;
    const Clock::time_point deadline = Clock::now() + std::chrono::seconds{5};
    while (Clock::now() < deadline) {
        for (TreeChange& change : tree.take_changes()) {
            seen.push_back(std::move(change));
        }
        if (mentions(seen, relative)) {
            return seen;
        }
        std::this_thread::sleep_for(std::chrono::milliseconds{10});
    }
    return seen;
}

void test_watcher(const std::filesystem::path& root) {
    ProjectTree tree;
    tree.set_root(root);
#if defined(_WIN32)
    VOXEL_CHECK(tree.watching());
#endif
    if (!tree.watching()) {
        return;
    }

    touch(root / "vox" / "added.vox", "VOX ");
    VOXEL_CHECK(mentions(drain_until(tree, "vox/added.vox"), "vox/added.vox"));
    VOXEL_CHECK(has_file(tree, "vox/added.vox"));

    touch(root / "build" / "obj" / "churn.o", "junk");
    std::this_thread::sleep_for(change_quiet_window * 3);
    std::vector<TreeChange> quiet;
    for (TreeChange& change : tree.take_changes()) {
        quiet.push_back(std::move(change));
    }
    VOXEL_CHECK(!mentions(quiet, "build/obj/churn.o"));

    std::error_code failure;
    std::filesystem::remove(root / "vox" / "added.vox", failure);
    VOXEL_CHECK(mentions(drain_until(tree, "vox/added.vox"), "vox/added.vox"));
    VOXEL_CHECK(!has_file(tree, "vox/added.vox"));
}

} // namespace

void test_project_tree() {
    const std::filesystem::path root = scratch_root();
    test_kinds();
    test_ignores();
    test_scan(root);
    test_operations(root);
    test_coalescer();
    test_watcher(root);
    std::error_code failure;
    std::filesystem::remove_all(root, failure);
}

} // namespace voxel::test
