#include "command/workspace.hpp"

#include "document/document_edit.hpp"
#include "session/attach.hpp"

#include <exception>
#include <system_error>
#include <utility>
#include <voxel/asset_library.hpp>
#include <voxel/document_file.hpp>
#include <voxel/guid.hpp>

namespace voxel::cli {

std::unique_ptr<OpenDocument>
load_document(Context& context, std::string_view spec, Failure& failure) {
    const std::optional<Located> located =
        resolve_document(context, spec, failure);
    if (!located.has_value()) {
        return nullptr;
    }
    std::error_code problem;
    const std::filesystem::file_time_type stamp =
        std::filesystem::last_write_time(located->path, problem);
    try {
        auto open = std::make_unique<OpenDocument>();
        open->located = *located;
        open->document = authoring::load_document(located->path);
        open->opened_at = stamp;
        open->document.set_saved_at(stamp);
        return open;
    } catch (const std::exception& reason) {
        failure = Failure{ExitCode::Document,
                          "document_rejected",
                          reason.what(),
                          located->relative,
                          {}};
        return nullptr;
    }
}

std::unique_ptr<OpenDocument>
fetch_document(Context& context, const Located& located, Failure& failure) {
    Value request = Value::object();
    request.set("request", "document");
    request.set("path", located.relative);
    const Reply reply = ask_session(*context.session(), request);
    if (!reply.ok) {
        failure = Failure{ExitCode::NoSession,
                          "session_refused",
                          reply.error,
                          located.relative,
                          {}};
        return nullptr;
    }
    const Value* text = reply.value.find("text");
    if (text == nullptr) {
        failure = Failure{ExitCode::NoSession,
                          "session_refused",
                          "The editor sent no document",
                          located.relative,
                          {}};
        return nullptr;
    }
    try {
        auto open = std::make_unique<OpenDocument>();
        open->located = located;
        authoring::DocumentState state = authoring::read_document_text(
            located.kind, text->as_text(), SceneSettings{});
        open->document = authoring::Document{located.kind, located.path,
                                             std::move(state), Guid{}};
        return open;
    } catch (const std::exception& reason) {
        failure = Failure{ExitCode::Document,
                          "document_rejected",
                          reason.what(),
                          located.relative,
                          {}};
        return nullptr;
    }
}

/**
 * @brief Sends a document's text to the attached editor as one undoable edit.
 * @param context The command context, which must hold a session.
 * @param open The document to send; its dirty flag is cleared on success.
 * @return The failure, or an empty optional on success.
 */
[[nodiscard]] std::optional<Failure> send_document(Context& context,
                                                   OpenDocument& open) {
    Value request = Value::object();
    request.set("request", "apply");
    request.set("path", open.located.relative);
    request.set("label", open.label.empty() ? std::string{"Edit"} : open.label);
    request.set("text", open.document.text());
    const Reply reply = ask_session(*context.session(), request);
    if (!reply.ok) {
        return Failure{ExitCode::NoSession,
                       "session_refused",
                       reply.error,
                       open.located.relative,
                       {}};
    }
    open.dirty = false;
    return std::nullopt;
}

std::optional<Failure> write_document(Context& context, OpenDocument& open) {
    if (context.session() != nullptr) {
        return send_document(context, open);
    }
    if (authoring::changed_on_disk(open.located.path, open.opened_at)) {
        return Failure{ExitCode::Document,
                       "changed_on_disk",
                       open.located.relative +
                           " changed on disk since this command opened it",
                       open.located.relative,
                       {}};
    }
    ensure_project_state_directory(context.root());
    try {
        const std::filesystem::path backup = context.state_directory();
        const Guid identity = authoring::save_document_file(
            open.document, open.located.path, backup);
        open.document.set_asset(identity);
        open.document.mark_saved();
    } catch (const std::exception& reason) {
        return Failure{ExitCode::Operation,
                       "save_failed",
                       reason.what(),
                       open.located.relative,
                       {}};
    }
    std::error_code problem;
    open.opened_at =
        std::filesystem::last_write_time(open.located.path, problem);
    open.document.set_saved_at(open.opened_at);
    open.dirty = false;
    return std::nullopt;
}

std::optional<Failure> resolve_node(const OpenDocument& open,
                                    const Address& address, Guid& node) {
    if (!address.entity.valid()) {
        return Failure{ExitCode::Usage,
                       "no_entity",
                       "This command needs an entity address",
                       format_address(open.located.relative, {}),
                       {}};
    }
    if (!has_node(open.document.content(), address.entity)) {
        return Failure{ExitCode::Usage,
                       "unknown_entity",
                       open.located.relative + " has no node " +
                           to_string(address.entity),
                       format_address(open.located.relative, address.entity),
                       {}};
    }
    node = address.entity;
    return std::nullopt;
}

Guid node_or_default(const OpenDocument& open, const Address& address) {
    if (address.entity.valid() &&
        has_node(open.document.content(), address.entity)) {
        return address.entity;
    }
    return {};
}

OpenDocument* open_document(Context& context, std::string_view spec,
                            Failure& failure) {
    return context.document(spec, failure);
}

std::optional<Failure> locate_asset_file(Context& context,
                                         std::string_view wanted,
                                         const AssetKindCheck& check,
                                         AssetFile& file) {
    AssetIndex& index = context.assets().index();
    std::string relative{wanted};
    if (const std::optional<Guid> identity = guid_from_string(wanted);
        identity.has_value()) {
        relative = index.path_for(*identity);
    }
    if (relative.empty()) {
        return Failure{ExitCode::Usage,
                       "unknown_asset",
                       "No asset in this project is " + std::string{wanted},
                       std::string{wanted},
                       {}};
    }
    const std::filesystem::path absolute = context.absolute(relative);
    std::error_code problem;
    if (!std::filesystem::exists(absolute, problem)) {
        return Failure{ExitCode::Usage,
                       "no_such_asset",
                       relative + " does not exist",
                       relative,
                       {}};
    }
    if (entry_kind_of(absolute) != check.kind) {
        return Failure{ExitCode::Usage,
                       std::string{check.error},
                       relative + " is not " + std::string{check.noun},
                       relative,
                       {}};
    }
    file = AssetFile{relative, absolute};
    return std::nullopt;
}

OpResult dry_run(Value result, std::string command) {
    result.set("command", std::move(command));
    result.set("dry_run", true);
    return fields(std::move(result));
}

OpResult saved(Context& context, OpenDocument& open, Value result,
               std::string command) {
    open.label = command;
    result.set("command", std::move(command));
    open.dirty = true;
    if (!context.deferred_saves()) {
        if (const std::optional<Failure> problem =
                write_document(context, open);
            problem.has_value()) {
            return failed(problem->code, problem->error, problem->message,
                          problem->address, problem->property);
        }
    }
    return fields(std::move(result));
}

} // namespace voxel::cli
