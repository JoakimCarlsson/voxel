#include "app/session_server.hpp"

#include "app/console_log.hpp"

#include <exception>
#include <memory>
#include <system_error>
#include <utility>
#include <voxel/desktop.hpp>
#include <voxel/document_file.hpp>

#ifdef _WIN32
#include <windows.h>
#else
#include <unistd.h>
#endif

namespace voxel::editor {
namespace {

using authoring::Value;

[[nodiscard]] std::uint64_t own_process_id() {
#ifdef _WIN32
    return static_cast<std::uint64_t>(GetCurrentProcessId());
#else
    return static_cast<std::uint64_t>(::getpid());
#endif
}

[[nodiscard]] Value refuse(std::string message) {
    Value out = Value::object();
    out.set("ok", false);
    out.set("error", std::move(message));
    return out;
}

[[nodiscard]] Value accept(Value result) {
    Value out = Value::object();
    out.set("ok", true);
    out.set("result", std::move(result));
    return out;
}

[[nodiscard]] std::string text_of(const Value& request, std::string_view key) {
    const Value* found = request.find(key);
    return found == nullptr ? std::string{} : found->as_text();
}

} // namespace

SessionServer::~SessionServer() {
    stop();
}

void SessionServer::start(const std::filesystem::path& root,
                          ConsoleLog& console) {
    stop();
    if (root.empty() || !allowed_) {
        return;
    }
    std::string error;
    if (!listener_.listen(error)) {
        console.warning("Could not advertise this session: " + error);
        return;
    }
    root_ = root;
    name_ = root.filename().string() + "-" + std::to_string(own_process_id());
    authoring::SessionInfo info;
    info.name = name_;
    info.pid = own_process_id();
    info.port = listener_.port();
    info.project = root.generic_string();
    if (!authoring::write_session(root, info)) {
        console.warning("Could not write the session file");
        listener_.close();
        return;
    }
    console.info("Session " + name_ +
                 " on 127.0.0.1:" + std::to_string(listener_.port()));
}

void SessionServer::stop() {
    if (!root_.empty()) {
        authoring::remove_session(root_);
        root_.clear();
    }
    listener_.close();
    name_.clear();
    served_ = 0;
}

void SessionServer::set_allowed(bool allowed) noexcept {
    allowed_ = allowed;
}

bool SessionServer::allowed() const noexcept {
    return allowed_;
}

bool SessionServer::listening() const noexcept {
    return listener_.listening();
}

std::uint16_t SessionServer::port() const noexcept {
    return listener_.port();
}

const std::string& SessionServer::name() const noexcept {
    return name_;
}

std::size_t SessionServer::served() const noexcept {
    return served_;
}

void SessionServer::poll(DocumentList& documents,
                         const std::filesystem::path& asset_root,
                         ConsoleLog& console) {
    if (!listener_.listening()) {
        return;
    }
    while (std::optional<authoring::Socket> client = listener_.accept()) {
        std::string line;
        if (!client->read_line(line, nullptr)) {
            continue;
        }
        const std::optional<Value> request = authoring::read_json(line);
        const Value reply =
            request.has_value()
                ? handle(documents, asset_root, *request, console)
                : refuse("the request is not a JSON object this build reads");
        std::string error;
        static_cast<void>(
            client->send_line(authoring::write_json(reply), error));
        ++served_;
    }
}

Value SessionServer::handle(DocumentList& documents,
                            const std::filesystem::path& asset_root,
                            const Value& request, ConsoleLog& console) {
    if (!allowed_) {
        return refuse("this editor is not accepting attached sessions");
    }
    const std::string what = text_of(request, "request");
    if (what == "focus") {
        raise_window();
        Value out = Value::object();
        out.set("name", name_);
        return accept(std::move(out));
    }
    if (what == "hello") {
        Value out = Value::object();
        out.set("name", name_);
        out.set("project", root_.generic_string());
        Value open = Value::array();
        for (std::size_t index = 0; index < documents.size(); ++index) {
            open.push(Value::text(documents.at(index).path().generic_string()));
        }
        out.set("documents", std::move(open));
        return accept(std::move(out));
    }
    if (what == "document" || what == "apply") {
        const std::string relative = text_of(request, "path");
        if (relative.empty()) {
            return refuse("the request names no document");
        }
        std::error_code problem;
        const std::filesystem::path path =
            (asset_root / relative).lexically_normal();
        std::size_t index = documents.find(path);
        if (index == DocumentList::not_found) {
            if (!std::filesystem::exists(path, problem)) {
                return refuse(relative + " does not exist");
            }
            try {
                Document opened =
                    path.extension() == ".prefab"
                        ? Document::prefab(path, load_prefab(path))
                        : Document::scene(path, load_scene(path));
                opened.set_saved_at(
                    std::filesystem::last_write_time(path, problem));
                index = documents.add(std::move(opened));
                console.info("Opened " + relative + " for an attached session");
            } catch (const std::exception& reason) {
                return refuse(reason.what());
            }
        }
        Document& document = documents.at(index);
        if (what == "document") {
            Value out = Value::object();
            out.set("path", relative);
            out.set("kind", document.kind() == DocumentKind::Prefab ? "prefab"
                                                                    : "scene");
            out.set("text", document.kind() == DocumentKind::Prefab
                                ? write_prefab_text(document.as_prefab())
                                : write_scene_text(document.as_scene()));
            return accept(std::move(out));
        }
        const std::string label = text_of(request, "label");
        try {
            DocumentState next;
            if (document.kind() == DocumentKind::Prefab) {
                PrefabAsset asset = read_prefab_text(text_of(request, "text"));
                next.content = std::move(asset.content);
                next.settings = document.settings();
            } else {
                SceneAsset asset = read_scene_text(text_of(request, "text"));
                next.content = std::move(asset.content);
                next.settings = asset.settings;
            }
            document.apply(std::make_unique<ReplaceStateCommand>(
                std::move(next), label.empty() ? std::string{"Edit"} : label));
        } catch (const std::exception& reason) {
            return refuse(reason.what());
        }
        documents.set_current(index);
        console.info(label + " from " + name_);
        Value out = Value::object();
        out.set("path", relative);
        out.set("label", label);
        return accept(std::move(out));
    }
    Document* document = documents.current();
    if (document == nullptr) {
        return refuse("this editor has no document open");
    }
    if (what == "undo" || what == "redo") {
        const bool can = what == "undo" ? document->history().can_undo()
                                        : document->history().can_redo();
        if (!can) {
            return refuse("there is nothing to " + what);
        }
        const std::string name{what == "undo"
                                   ? document->history().undo_name()
                                   : document->history().redo_name()};
        if (what == "undo") {
            document->undo();
        } else {
            document->redo();
        }
        Value out = Value::object();
        out.set("entry", name);
        out.set("document", document->path().filename().generic_string());
        return accept(std::move(out));
    }
    if (what == "history") {
        Value out = Value::array();
        Value row = Value::object();
        row.set("document", document->path().filename().generic_string());
        row.set("depth",
                static_cast<std::int64_t>(document->history().depth()));
        row.set("undo", std::string{document->history().undo_name()});
        row.set("redo", std::string{document->history().redo_name()});
        row.set("modified", document->modified());
        out.push(std::move(row));
        return accept(std::move(out));
    }
    return refuse("this editor does not answer " + what);
}

} // namespace voxel::editor
