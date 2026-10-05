#include "ops/lock.hpp"
#include "session/session.hpp"
#include "session/socket.hpp"
#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <atomic>
#include <chrono>
#include <mutex>
#include <thread>
#include <utility>
#include <voxel/document_file.hpp>

namespace voxel::cli::test {
namespace {

class StubEditor final {
  public:
    StubEditor(const std::filesystem::path& root, std::string text)
        : text_{std::move(text)} {
        std::string error;
        if (!listener_.listen(error)) {
            return;
        }
        authoring::SessionInfo info;
        info.name = "stub";
        info.pid = current_process_id();
        info.port = listener_.port();
        info.project = root.generic_string();
        started_ = authoring::write_session(root, info);
        root_ = root;
        worker_ = std::thread{[this] { serve(); }};
    }

    ~StubEditor() {
        running_.store(false);
        if (worker_.joinable()) {
            worker_.join();
        }
        listener_.close();
        if (!root_.empty()) {
            authoring::remove_session(root_);
        }
    }

    StubEditor(StubEditor&&) = delete;
    StubEditor& operator=(StubEditor&&) = delete;
    StubEditor(const StubEditor&) = delete;
    StubEditor& operator=(const StubEditor&) = delete;

    [[nodiscard]] bool started() const noexcept {
        return started_;
    }

    [[nodiscard]] std::string applied_label() {
        const std::lock_guard<std::mutex> lock{mutex_};
        return label_;
    }

    [[nodiscard]] std::string document() {
        const std::lock_guard<std::mutex> lock{mutex_};
        return text_;
    }

    [[nodiscard]] int undos() const noexcept {
        return undos_.load();
    }

    void refuse_everything() {
        refusing_.store(true);
    }

  private:
    void serve() {
        while (running_.load()) {
            std::optional<authoring::Socket> client = listener_.accept();
            if (!client.has_value()) {
                std::this_thread::sleep_for(std::chrono::milliseconds{2});
                continue;
            }
            std::string line;
            if (!client->read_line(line, nullptr)) {
                continue;
            }
            const std::optional<Value> request = read_json(line);
            Value reply = Value::object();
            if (!request.has_value() || refusing_.load()) {
                reply.set("ok", false);
                reply.set("error", std::string{"refused"});
            } else {
                reply = answer(*request);
            }
            std::string error;
            static_cast<void>(client->send_line(write_json(reply), error));
        }
    }

    [[nodiscard]] Value answer(const Value& request) {
        const Value* what = request.find("request");
        const std::string kind =
            what == nullptr ? std::string{} : what->as_text();
        Value result = Value::object();
        if (kind == "hello") {
            result.set("name", std::string{"stub"});
            result.set("documents", Value::array());
        } else if (kind == "document") {
            const std::lock_guard<std::mutex> lock{mutex_};
            result.set("text", text_);
        } else if (kind == "apply") {
            const std::lock_guard<std::mutex> lock{mutex_};
            const Value* text = request.find("text");
            const Value* label = request.find("label");
            if (text != nullptr) {
                text_ = text->as_text();
            }
            label_ = label == nullptr ? std::string{} : label->as_text();
            result.set("path", std::string{"scenes/main.scene"});
        } else if (kind == "undo") {
            ++undos_;
            result.set("entry", std::string{"Rename"});
        } else {
            Value refusal = Value::object();
            refusal.set("ok", false);
            refusal.set("error", "this editor does not answer " + kind);
            return refusal;
        }
        Value reply = Value::object();
        reply.set("ok", true);
        reply.set("result", std::move(result));
        return reply;
    }

    authoring::Listener listener_;
    std::filesystem::path root_;
    std::string text_;
    std::string label_;
    std::mutex mutex_;
    std::thread worker_;
    std::atomic<bool> running_{true};
    std::atomic<bool> refusing_{false};
    std::atomic<int> undos_{0};
    bool started_{false};
};

} // namespace

void test_attached_session() {
    const TempProject project;
    const SceneAsset original = load_scene(project.scene_path());
    StubEditor editor{project.root(), write_scene_text(original)};
    VOXEL_CHECK(editor.started());
    if (!editor.started()) {
        return;
    }

    const Execution listed = project.run({"session", "list"});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(listed.result.value.items().size() == 1);

    const Execution attached = project.run({"session", "attach"});
    VOXEL_CHECK(attached.result.ok());
    VOXEL_CHECK(text_at(attached.result.value, "name") == "stub");

    const Execution status = project.run({"session", "status"});
    VOXEL_CHECK(status.result.ok());
    VOXEL_CHECK(flag_at(status.result.value, "reachable"));

    const std::string child =
        "scenes/main.scene#" + to_string(project.sample().child);
    const Execution renamed =
        project.run({"entity", "rename", child, "From the CLI", "--attach"});
    VOXEL_CHECK(renamed.result.ok());
    VOXEL_CHECK(editor.applied_label() == "Rename");

    const SceneAsset in_editor = read_scene_text(editor.document());
    VOXEL_CHECK(node_name(in_editor.content, project.sample().child) ==
                "From the CLI");
    VOXEL_CHECK(node_name(load_scene(project.scene_path()).content,
                          project.sample().child) == "Child");

    const Execution shown = project.run({"scene", "show", child, "--attach"});
    VOXEL_CHECK(shown.result.ok());
    VOXEL_CHECK(text_at(shown.result.value, "name") == "From the CLI");

    const std::string light =
        "scenes/main.scene#" + to_string(project.sample().light);
    const Execution sounded = project.run(
        {"component", "add", light, "voxel.audio_source", "--attach"});
    VOXEL_CHECK(sounded.result.ok());
    VOXEL_CHECK(editor.applied_label() == "Add Component");
    const SceneAsset sounding = read_scene_text(editor.document());
    const EntityRecord* emitter =
        find_entity(sounding.content, project.sample().light);
    VOXEL_CHECK(emitter != nullptr &&
                emitter->find_component(component_keys::audio_source) !=
                    nullptr);
    const SceneAsset saved = load_scene(project.scene_path());
    const EntityRecord* on_disk =
        find_entity(saved.content, project.sample().light);
    VOXEL_CHECK(on_disk != nullptr &&
                on_disk->find_component(component_keys::audio_source) ==
                    nullptr);

    const Execution undone = project.run({"undo"});
    VOXEL_CHECK(undone.result.ok());
    VOXEL_CHECK(editor.undos() == 1);

    const Execution unsupported = project.run({"history"});
    VOXEL_CHECK(!unsupported.result.ok());
    VOXEL_CHECK(unsupported.result.code() == ExitCode::NoSession);
    VOXEL_CHECK(unsupported.result.error_key() == "session_refused");

    editor.refuse_everything();
    const Execution refused =
        project.run({"entity", "rename", child, "Nope", "--attach"});
    VOXEL_CHECK(!refused.result.ok());
    VOXEL_CHECK(refused.result.code() == ExitCode::NoSession);
    VOXEL_CHECK(node_name(load_scene(project.scene_path()).content,
                          project.sample().child) == "Child");
}

} // namespace voxel::cli::test
