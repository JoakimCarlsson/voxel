//! The `session`, `undo`, `redo` and `history` commands: finding and talking to
//! a running editor.

use voxel_authoring::session::{Reply, Request, ask_session, choose_session, find_sessions};

use crate::command::{CommandSpec, Context, Invocation};
use crate::output::{ExitCode, OpResult, Shape, Value, failed, fields, rows};

/// The commands of this module in no particular order.
pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(
            "session",
            "list",
            "Editors open on this project",
            session_list,
        )
        .reporting_schema(),
        CommandSpec::new(
            "session",
            "attach",
            "Talk to a running editor",
            session_attach,
        )
        .reporting_schema(),
        CommandSpec::new(
            "session",
            "status",
            "Whether a session is reachable",
            session_status,
        )
        .reporting_schema(),
        CommandSpec::new(
            "undo",
            "",
            "Undo the last entry in the attached editor's history",
            session_undo,
        )
        .reporting_schema(),
        CommandSpec::new(
            "redo",
            "",
            "Redo the last undone entry in the attached editor",
            session_redo,
        )
        .reporting_schema(),
        CommandSpec::new(
            "history",
            "",
            "The attached editor's undo history",
            session_history,
        )
        .reporting_schema(),
    ]
}

/// Sends a request to the editor session and returns its reply as a result of
/// the given shape.
fn forward(context: &Context, request: &Request, shape: Shape) -> OpResult {
    let session = match choose_session(context.root(), &context.options().session) {
        Ok(session) => session,
        Err(failure) => return failed(ExitCode::NoSession, failure.code, failure.message),
    };
    let reply = ask_session(&session, request);
    if !reply.ok {
        return failed(ExitCode::NoSession, "session_refused", reply.error);
    }
    OpResult {
        shape,
        value: Value::from_document(&reply.value),
        ..OpResult::default()
    }
}

/// Lists the editors open on this project.
fn session_list(context: &mut Context, _call: &Invocation) -> OpResult {
    let mut out = Value::array();
    for entry in find_sessions(context.root()) {
        let mut row = Value::object();
        row.set("name", entry.name);
        row.set("endpoint", entry.endpoint);
        row.set("pid", i64::try_from(entry.pid).unwrap_or(i64::MAX));
        row.set("project", entry.project);
        out.push(row);
    }
    rows(out)
}

/// Talks to a running editor.
fn session_attach(context: &mut Context, _call: &Invocation) -> OpResult {
    forward(context, &Request::Hello, Shape::Fields)
}

/// Reports whether a session is reachable.
fn session_status(context: &mut Context, _call: &Invocation) -> OpResult {
    let sessions = find_sessions(context.root());
    let mut out = Value::object();
    out.set("project", crate::command::paths::generic(context.root()));
    out.set("sessions", Value::count(sessions.len()));
    out.set("attach", context.options().attach);
    out.set("wanted", context.options().session.as_str());
    let Some(first) = sessions.first() else {
        return fields(out);
    };
    out.set("name", first.name.as_str());
    out.set("endpoint", first.endpoint.as_str());
    let reply: Reply = ask_session(first, &Request::Hello);
    out.set("reachable", reply.ok);
    if !reply.ok {
        out.set("message", reply.error);
    }
    fields(out)
}

/// Undoes the last entry in the attached editor's history.
fn session_undo(context: &mut Context, _call: &Invocation) -> OpResult {
    forward(context, &Request::Undo, Shape::Fields)
}

/// Redoes the last undone entry in the attached editor.
fn session_redo(context: &mut Context, _call: &Invocation) -> OpResult {
    forward(context, &Request::Redo, Shape::Fields)
}

/// The attached editor's undo history.
fn session_history(context: &mut Context, _call: &Invocation) -> OpResult {
    forward(context, &Request::History, Shape::Rows)
}
