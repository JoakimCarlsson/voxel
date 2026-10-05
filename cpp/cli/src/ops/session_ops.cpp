#include "ops/ops.hpp"
#include "session/attach.hpp"

#include <utility>

namespace voxel::cli {
namespace {

/**
 * @brief Sends a request to the editor session and returns its reply as a
 * result.
 * @param context The command context.
 * @param request The request object.
 * @param shape The layout of the reply.
 * @return The reply, or a NoSession failure.
 */
[[nodiscard]] OpResult forward(Context& context, const Value& request,
                               Shape shape) {
    Failure failure;
    const std::optional<SessionEntry> session =
        choose_session(context.root(), context.options().session, failure);
    if (!session.has_value()) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    const Reply reply = ask_session(*session, request);
    if (!reply.ok) {
        return failed(ExitCode::NoSession, "session_refused", reply.error);
    }
    OpResult result;
    result.shape = shape;
    result.value = reply.value;
    return result;
}

} // namespace

OpResult session_list(Context& context, const Invocation&) {
    Value out = Value::array();
    for (const SessionEntry& entry : find_sessions(context.root())) {
        Value row = Value::object();
        row.set("name", entry.name);
        row.set("endpoint", entry.endpoint);
        row.set("pid", static_cast<std::int64_t>(entry.pid));
        row.set("project", entry.project);
        out.push(std::move(row));
    }
    return rows(std::move(out));
}

OpResult session_attach(Context& context, const Invocation&) {
    Value request = Value::object();
    request.set("request", "hello");
    return forward(context, request, Shape::Fields);
}

OpResult session_status(Context& context, const Invocation&) {
    const std::vector<SessionEntry> sessions = find_sessions(context.root());
    Value out = Value::object();
    out.set("project", context.root().generic_string());
    out.set("sessions", static_cast<std::int64_t>(sessions.size()));
    out.set("attach", context.options().attach);
    out.set("wanted", context.options().session);
    if (sessions.empty()) {
        return fields(std::move(out));
    }
    out.set("name", sessions.front().name);
    out.set("endpoint", sessions.front().endpoint);
    Value request = Value::object();
    request.set("request", "hello");
    const Reply reply = ask_session(sessions.front(), request);
    out.set("reachable", reply.ok);
    if (!reply.ok) {
        out.set("message", reply.error);
    }
    return fields(std::move(out));
}

OpResult session_undo(Context& context, const Invocation&) {
    Value request = Value::object();
    request.set("request", "undo");
    return forward(context, request, Shape::Fields);
}

OpResult session_redo(Context& context, const Invocation&) {
    Value request = Value::object();
    request.set("request", "redo");
    return forward(context, request, Shape::Fields);
}

OpResult session_history(Context& context, const Invocation&) {
    Value request = Value::object();
    request.set("request", "history");
    return forward(context, request, Shape::Rows);
}

} // namespace voxel::cli
