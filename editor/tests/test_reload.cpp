#include "app/authoring.hpp"
#include "tests/check.hpp"

#include <chrono>
#include <filesystem>
#include <string>
#include <system_error>
#include <thread>
#include <voxel/document_file.hpp>

namespace voxel::editor::test {
namespace {

class TempScene final {
  public:
    TempScene() {
        const auto stamp =
            std::chrono::steady_clock::now().time_since_epoch().count();
        std::error_code failure;
        root_ = std::filesystem::temp_directory_path(failure) /
                ("voxel-reload-" + std::to_string(stamp));
        std::filesystem::create_directories(root_, failure);
        path_ = root_ / "main.scene";
        SceneAsset asset;
        EntityRecord entity = make_entity("Root");
        id_ = entity.id;
        asset.content.entities.push_back(std::move(entity));
        static_cast<void>(save_scene(asset, path_));
    }

    ~TempScene() {
        std::error_code failure;
        std::filesystem::remove_all(root_, failure);
    }

    TempScene(TempScene&&) = delete;
    TempScene& operator=(TempScene&&) = delete;
    TempScene(const TempScene&) = delete;
    TempScene& operator=(const TempScene&) = delete;

    [[nodiscard]] const std::filesystem::path& path() const noexcept {
        return path_;
    }
    [[nodiscard]] Guid entity() const noexcept {
        return id_;
    }

    [[nodiscard]] Document open() const {
        std::error_code failure;
        Document document = Document::scene(path_, load_scene(path_));
        document.set_saved_at(std::filesystem::last_write_time(path_, failure));
        return document;
    }

    void write_outside(const std::string& name) const {
        std::this_thread::sleep_for(std::chrono::milliseconds{20});
        SceneAsset asset = load_scene(path_);
        set_node_name(asset.content, id_, name);
        static_cast<void>(save_scene(asset, path_));
    }

  private:
    std::filesystem::path root_;
    std::filesystem::path path_;
    Guid id_{};
};

} // namespace

void test_reload_document() {
    const TempScene scene;

    Document untouched = scene.open();
    std::string message;
    VOXEL_CHECK(reload_document(untouched, message) ==
                ReloadOutcome::Unchanged);

    Document clean = scene.open();
    clean.selection().set(scene.entity());
    scene.write_outside("Renamed outside");
    VOXEL_CHECK(reload_document(clean, message) == ReloadOutcome::Reloaded);
    VOXEL_CHECK(node_name(clean.content(), scene.entity()) ==
                "Renamed outside");
    VOXEL_CHECK(!clean.modified());
    VOXEL_CHECK(clean.selection().contains(scene.entity()));
    VOXEL_CHECK(clean.take_change() == DocumentChange::Structure);
    VOXEL_CHECK(reload_document(clean, message) == ReloadOutcome::Unchanged);

    Document dirty = scene.open();
    rename_node(dirty, scene.entity(), "Edited here");
    VOXEL_CHECK(dirty.modified());
    scene.write_outside("Renamed again");
    VOXEL_CHECK(reload_document(dirty, message) == ReloadOutcome::Conflict);
    VOXEL_CHECK(node_name(dirty.content(), scene.entity()) == "Edited here");
    VOXEL_CHECK(message.find("unsaved") != std::string::npos);

    Document gone = scene.open();
    gone.set_path(scene.path().parent_path() / "missing.scene");
    VOXEL_CHECK(reload_document(gone, message) == ReloadOutcome::Unchanged);
}

} // namespace voxel::editor::test
