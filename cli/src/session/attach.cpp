#include "session/attach.hpp"

#include "session/session.hpp"
#include "session/socket.hpp"

#include <string>
#include <utility>

namespace voxel::cli {

std::filesystem::path session_file(const std::filesystem::path& root) {
    return authoring::session_path(root);
}

std::vector<SessionEntry> find_sessions(const std::filesystem::path& root) {
    std::vector<SessionEntry> found;
    const std::optional<authoring::SessionInfo> info =
        authoring::read_session(root);
    if (!info.has_value()) {
        return found;
    }
    if (!authoring::process_running(info->pid)) {
        authoring::remove_session(root);
        return found;
    }
    SessionEntry entry;
    entry.name = info->name;
    entry.endpoint = "127.0.0.1:" + std::to_string(info->port);
    entry.pid = info->pid;
    entry.project = info->project;
    found.push_back(std::move(entry));
    return found;
}

Reply ask_session(const SessionEntry& session, const Value& request) {
    Reply reply;
    const std::size_t colon = session.endpoint.rfind(':');
    if (colon == std::string::npos) {
        reply.error = "the session has no endpoint";
        return reply;
    }
    const auto port = static_cast<std::uint16_t>(
        std::stoul(session.endpoint.substr(colon + 1)));
    std::string error;
    authoring::Socket connection = authoring::Socket::connect(port, error);
    if (!connection.valid()) {
        reply.error = "could not reach the editor: " + error;
        return reply;
    }
    if (!connection.send_line(write_json(request), error)) {
        reply.error = error;
        return reply;
    }
    std::string line;
    if (!connection.read_line(line, &error)) {
        reply.error = error;
        return reply;
    }
    const std::optional<Value> parsed = read_json(line);
    if (!parsed.has_value()) {
        reply.error = "the editor sent a reply this build cannot read";
        return reply;
    }
    const Value* ok = parsed->find("ok");
    reply.ok = ok != nullptr && ok->as_bool();
    if (!reply.ok) {
        const Value* message = parsed->find("error");
        reply.error = message == nullptr ? "the editor refused the command"
                                         : message->as_text();
        return reply;
    }
    const Value* result = parsed->find("result");
    reply.value = result == nullptr ? *parsed : *result;
    return reply;
}

std::optional<SessionEntry> choose_session(const std::filesystem::path& root,
                                           const std::string& wanted,
                                           Failure& failure) {
    const std::vector<SessionEntry> sessions = find_sessions(root);
    if (sessions.empty()) {
        failure = Failure{ExitCode::NoSession,
                          "no_session",
                          "No editor is open on this project",
                          {},
                          {}};
        return std::nullopt;
    }
    for (const SessionEntry& entry : sessions) {
        if (wanted.empty() || entry.name == wanted) {
            return entry;
        }
    }
    failure = Failure{ExitCode::NoSession,
                      "no_such_session",
                      "No session here is named " + wanted,
                      {},
                      {}};
    return std::nullopt;
}

} // namespace voxel::cli
