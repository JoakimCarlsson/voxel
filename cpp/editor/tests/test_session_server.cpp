#include "app/console_log.hpp"
#include "app/session_server.hpp"
#include "tests/check.hpp"

#include <chrono>
#include <filesystem>
#include <fstream>
#include <future>
#include <sstream>
#include <string>
#include <system_error>
#include <voxel/document_file.hpp>
#include <voxel/project.hpp>

namespace voxel::editor::test {
namespace {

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

/**
 * @brief Quotes text as a JSON string.
 * @param text Text to quote.
 */
[[nodiscard]] std::string quoted(const std::string& text) {
    std::string out{"\""};
    for (const char character : text) {
        switch (character) {
        case '"':
            out += "\\\"";
            break;
        case '\\':
            out += "\\\\";
            break;
        case '\n':
            out += "\\n";
            break;
        case '\r':
            out += "\\r";
            break;
        case '\t':
            out += "\\t";
            break;
        default:
            out += character;
        }
    }
    return out + "\"";
}

/**
 * @brief Builds a request that names no document.
 * @param what Request name.
 */
[[nodiscard]] std::string request_of(const std::string& what) {
    return "{\"request\":" + quoted(what) + "}";
}

/**
 * @brief Sends a request to the server over its socket while polling it.
 * @param server Server to ask.
 * @param documents Open documents the server edits.
 * @param root Project asset root.
 * @param console Console that reports activity.
 * @param request The request as JSON text.
 */
[[nodiscard]] SessionReply ask(SessionServer& server,
                               authoring::DocumentList& documents,
                               const std::filesystem::path& root,
                               ConsoleLog& console,
                               const std::string& request) {
    const std::uint16_t port = server.port();
    std::future<SessionReply> reply =
        std::async(std::launch::async,
                   [&request, port] { return ask_session(port, request); });
    while (reply.wait_for(std::chrono::milliseconds{1}) !=
           std::future_status::ready) {
        server.poll(documents, root, console);
    }
    return reply.get();
}

/**
 * @brief Reads a whole file.
 * @param path File to read.
 */
[[nodiscard]] std::string read_all(const std::filesystem::path& path) {
    std::ifstream stream{path, std::ios::binary};
    std::ostringstream text;
    text << stream.rdbuf();
    return text.str();
}

} // namespace

void test_session_server() {
    const TempProject project;
    ConsoleLog console;
    SessionServer server;
    DocumentList documents;
    const std::filesystem::path session_file =
        project.root() / ".voxel-editor" / "session.json";

    server.start(project.root(), console);
    VOXEL_CHECK(server.listening());
    VOXEL_CHECK(server.port() != 0);
    VOXEL_CHECK(read_all(session_file)
                    .find("\"port\":" + std::to_string(server.port())) !=
                std::string::npos);

    const auto accepted = [&](const std::string& request) {
        return ask(server, documents, project.root(), console, request)
            .accepted;
    };
    const auto answered = [&](const std::string& request) {
        return ask(server, documents, project.root(), console, request);
    };

    const SessionReply hello = answered(request_of("hello"));
    VOXEL_CHECK(hello.accepted);
    VOXEL_CHECK(hello.text.find("\"name\"") != std::string::npos);

    const std::string document_request =
        "{\"request\":\"document\",\"path\":\"scenes/main.scene\"}";
    const SessionReply document = answered(document_request);
    VOXEL_CHECK(document.accepted);
    VOXEL_CHECK(documents.size() == 1);
    VOXEL_CHECK(document.text.find("\"kind\":\"scene\"") != std::string::npos);

    const std::filesystem::path scene_path =
        project.root() / "scenes" / "main.scene";
    SceneAsset edited = load_scene(scene_path);
    set_node_name(edited.content, project.entity(), "Renamed by an agent");
    const std::string apply =
        "{\"request\":\"apply\",\"path\":\"scenes/main.scene\","
        "\"label\":\"Rename\",\"text\":" +
        quoted(write_scene_text(edited)) + "}";
    VOXEL_CHECK(accepted(apply));
    VOXEL_CHECK(documents.current() != nullptr);
    VOXEL_CHECK(node_name(documents.current()->content(), project.entity()) ==
                "Renamed by an agent");
    VOXEL_CHECK(documents.current()->modified());
    VOXEL_CHECK(documents.current()->history().can_undo());
    VOXEL_CHECK(documents.current()->history().undo_name() == "Rename");
    VOXEL_CHECK(node_name(load_scene(scene_path).content, project.entity()) ==
                "Root");

    VOXEL_CHECK(accepted(request_of("focus")));

    const SessionReply history = answered(request_of("history"));
    VOXEL_CHECK(history.accepted);
    VOXEL_CHECK(history.text.find("\"depth\":1") != std::string::npos);

    VOXEL_CHECK(accepted(request_of("undo")));
    VOXEL_CHECK(node_name(documents.current()->content(), project.entity()) ==
                "Root");

    VOXEL_CHECK(accepted(request_of("redo")));
    VOXEL_CHECK(node_name(documents.current()->content(), project.entity()) ==
                "Renamed by an agent");

    VOXEL_CHECK(!accepted(request_of("redo")));

    VOXEL_CHECK(!accepted(
        "{\"request\":\"document\",\"path\":\"scenes/nothing.scene\"}"));

    VOXEL_CHECK(!accepted(request_of("evaluate")));

    server.set_allowed(false);
    VOXEL_CHECK(!accepted(request_of("hello")));

    server.stop();
    VOXEL_CHECK(!server.listening());
    VOXEL_CHECK(!std::filesystem::exists(session_file));
}

} // namespace voxel::editor::test
