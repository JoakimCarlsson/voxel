#include "app/console_log.hpp"
#include "app/session_server.hpp"
#include "tests/check.hpp"

#include <chrono>
#include <filesystem>
#include <string>
#include <system_error>
#include <voxel/document_file.hpp>
#include <voxel/project.hpp>

namespace voxel::editor::test {
namespace {

using authoring::Value;

class TempProject final {
  public:
    TempProject() {
        const auto stamp =
            std::chrono::steady_clock::now().time_since_epoch().count();
        std::error_code failure;
        root_ = std::filesystem::temp_directory_path(failure) /
                ("voxel-session-" + std::to_string(stamp));
        std::filesystem::create_directories(root_ / "scenes", failure);
        ProjectSettings settings;
        settings.name = "Session";
        settings.asset_root = ".";
        static_cast<void>(save_project(root_, settings));
        SceneAsset asset;
        EntityRecord entity = make_entity("Root");
        id_ = entity.id;
        asset.content.entities.push_back(std::move(entity));
        static_cast<void>(save_scene(asset, root_ / "scenes" / "main.scene"));
    }

    ~TempProject() {
        std::error_code failure;
        std::filesystem::remove_all(root_, failure);
    }

    TempProject(TempProject&&) = delete;
    TempProject& operator=(TempProject&&) = delete;
    TempProject(const TempProject&) = delete;
    TempProject& operator=(const TempProject&) = delete;

    [[nodiscard]] const std::filesystem::path& root() const noexcept {
        return root_;
    }
    [[nodiscard]] Guid entity() const noexcept {
        return id_;
    }

  private:
    std::filesystem::path root_;
    Guid id_{};
};

[[nodiscard]] Value request_of(const std::string& what) {
    Value request = Value::object();
    request.set("request", what);
    return request;
}

[[nodiscard]] const Value& result_of(const Value& reply) {
    static const Value empty;
    const Value* found = reply.find("result");
    return found == nullptr ? empty : *found;
}

[[nodiscard]] bool accepted(const Value& reply) {
    const Value* ok = reply.find("ok");
    return ok != nullptr && ok->as_bool();
}

} // namespace

void test_session_server() {
    const TempProject project;
    ConsoleLog console;
    SessionServer server;
    DocumentList documents;

    server.start(project.root(), console);
    VOXEL_CHECK(server.listening());
    VOXEL_CHECK(server.port() != 0);
    const std::optional<authoring::SessionInfo> advertised =
        authoring::read_session(project.root());
    VOXEL_CHECK(advertised.has_value());
    VOXEL_CHECK(advertised.has_value() && advertised->port == server.port());

    const Value hello =
        server.handle(documents, project.root(), request_of("hello"), console);
    VOXEL_CHECK(accepted(hello));
    VOXEL_CHECK(result_of(hello).find("name") != nullptr);

    Value fetch = request_of("document");
    fetch.set("path", std::string{"scenes/main.scene"});
    const Value document =
        server.handle(documents, project.root(), fetch, console);
    VOXEL_CHECK(accepted(document));
    VOXEL_CHECK(documents.size() == 1);
    const Value* text = result_of(document).find("text");
    VOXEL_CHECK(text != nullptr);
    if (text == nullptr) {
        return;
    }

    SceneAsset edited = read_scene_text(text->as_text());
    set_node_name(edited.content, project.entity(), "Renamed by an agent");
    Value apply = request_of("apply");
    apply.set("path", std::string{"scenes/main.scene"});
    apply.set("label", std::string{"Rename"});
    apply.set("text", write_scene_text(edited));
    const Value applied =
        server.handle(documents, project.root(), apply, console);
    VOXEL_CHECK(accepted(applied));
    VOXEL_CHECK(documents.current() != nullptr);
    VOXEL_CHECK(node_name(documents.current()->content(), project.entity()) ==
                "Renamed by an agent");
    VOXEL_CHECK(documents.current()->modified());
    VOXEL_CHECK(documents.current()->history().can_undo());
    VOXEL_CHECK(documents.current()->history().undo_name() == "Rename");
    VOXEL_CHECK(
        node_name(load_scene(project.root() / "scenes" / "main.scene").content,
                  project.entity()) == "Root");

    const Value focused =
        server.handle(documents, project.root(), request_of("focus"), console);
    VOXEL_CHECK(accepted(focused));

    const Value history = server.handle(documents, project.root(),
                                        request_of("history"), console);
    VOXEL_CHECK(accepted(history));
    VOXEL_CHECK(result_of(history).items().size() == 1);

    const Value undone =
        server.handle(documents, project.root(), request_of("undo"), console);
    VOXEL_CHECK(accepted(undone));
    VOXEL_CHECK(node_name(documents.current()->content(), project.entity()) ==
                "Root");

    const Value redone =
        server.handle(documents, project.root(), request_of("redo"), console);
    VOXEL_CHECK(accepted(redone));
    VOXEL_CHECK(node_name(documents.current()->content(), project.entity()) ==
                "Renamed by an agent");

    const Value again =
        server.handle(documents, project.root(), request_of("redo"), console);
    VOXEL_CHECK(!accepted(again));

    Value missing = request_of("document");
    missing.set("path", std::string{"scenes/nothing.scene"});
    VOXEL_CHECK(
        !accepted(server.handle(documents, project.root(), missing, console)));

    VOXEL_CHECK(!accepted(server.handle(documents, project.root(),
                                        request_of("evaluate"), console)));

    server.set_allowed(false);
    VOXEL_CHECK(!accepted(server.handle(documents, project.root(),
                                        request_of("hello"), console)));

    server.stop();
    VOXEL_CHECK(!server.listening());
    VOXEL_CHECK(!authoring::read_session(project.root()).has_value());
}

} // namespace voxel::editor::test
