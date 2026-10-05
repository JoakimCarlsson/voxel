#include "tests/check.hpp"

#include <filesystem>
#include <fstream>
#include <string>
#include <system_error>
#include <voxel/asset_meta.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] std::filesystem::path fresh_root() {
    std::error_code failed;
    const std::filesystem::path root =
        std::filesystem::temp_directory_path(failed) / "voxel_asset_tests";
    std::filesystem::remove_all(root, failed);
    std::filesystem::create_directories(root / "crates", failed);
    return root;
}

void touch(const std::filesystem::path& path, const char* content) {
    std::ofstream file{path, std::ios::binary | std::ios::trunc};
    file << content;
}

} // namespace

void test_asset_meta() {
    const std::filesystem::path root = fresh_root();
    const std::filesystem::path model = root / "crates" / "wooden.vox";
    touch(model, "VOX ");

    VOXEL_CHECK(is_asset_path(model));
    VOXEL_CHECK(!is_asset_path(root / "notes.txt"));
    VOXEL_CHECK(asset_meta_path(model).filename() == "wooden.vox.meta");
    VOXEL_CHECK(!load_asset_meta(model).has_value());

    const AssetMeta meta = ensure_asset_meta(model);
    VOXEL_CHECK(meta.id.valid());
    VOXEL_CHECK(ensure_asset_meta(model).id == meta.id);

    AssetIndex index;
    index.set_root(root);
    index.scan();
    VOXEL_CHECK(index.entries().size() == 1);
    VOXEL_CHECK(index.path_for(meta.id) == "crates/wooden.vox");
    VOXEL_CHECK(index.id_for("crates/wooden.vox") == meta.id);
    VOXEL_CHECK(index.absolute_for(meta.id) == model);
    VOXEL_CHECK(index.duplicates().empty());
    VOXEL_CHECK(index.path_for(generate_guid()).empty());

    std::string error;
    const std::filesystem::path moved = root / "props.vox";
    VOXEL_CHECK(
        move_asset(AssetMove{model, moved, root / ".voxel-editor"}, error));
    VOXEL_CHECK(error.empty());
    std::error_code failed;
    VOXEL_CHECK(!std::filesystem::exists(model, failed));
    VOXEL_CHECK(std::filesystem::exists(asset_meta_path(moved), failed));
    const std::optional<AssetMeta> moved_meta = load_asset_meta(moved);
    VOXEL_CHECK(moved_meta.has_value());
    VOXEL_CHECK(moved_meta.has_value() && moved_meta->id == meta.id);
    bool journal_left = false;
    for (const std::filesystem::directory_entry& entry :
         std::filesystem::directory_iterator{root / ".voxel-editor", failed}) {
        journal_left = journal_left || entry.path().extension() == ".move";
    }
    VOXEL_CHECK(!journal_left);

    const std::filesystem::path copy = root / "props_copy.vox";
    const Guid duplicated = duplicate_asset(moved, copy, error);
    VOXEL_CHECK(duplicated.valid() && duplicated != meta.id);

    index.scan();
    VOXEL_CHECK(index.entries().size() == 2);
    VOXEL_CHECK(index.duplicates().empty());

    const std::filesystem::path clashing = root / "clash.vox";
    touch(clashing, "VOX ");
    save_asset_meta(clashing, AssetMeta{meta.id});
    index.scan();
    VOXEL_CHECK(!index.duplicates().empty());

    VOXEL_CHECK(
        !move_asset(AssetMove{copy, moved, root / ".voxel-editor"}, error));
    VOXEL_CHECK(!error.empty());
}

} // namespace voxel::test
