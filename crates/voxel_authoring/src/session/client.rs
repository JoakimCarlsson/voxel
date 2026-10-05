//! The client side of the session protocol: finding the editor session of a
//! project and calling it.

use std::path::Path;

use voxel_document::Value;

use super::file::{read_session, remove_session};
use super::message::{Reply, Request, parse_reply, to_line};
use super::process::process_running;
use super::socket::Connection;

/// A running editor that accepts attached commands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionEntry {
    /// The session name.
    pub name: String,
    /// The loopback endpoint, as `127.0.0.1:<port>`.
    pub endpoint: String,
    /// The operating system process id of the editor.
    pub pid: u64,
    /// The project root the editor has open.
    pub project: String,
}

/// Why no editor session could be chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFailure {
    /// The machine-readable code: `no_session` or `no_such_session`.
    pub code: &'static str,
    /// What is wrong.
    pub message: String,
}

/// Finds the live editor sessions of a project, removing a stale announcement;
/// at most one.
pub fn find_sessions(root: &Path) -> Vec<SessionEntry> {
    let Some(info) = read_session(root) else {
        return Vec::new();
    };
    if !process_running(info.pid) {
        remove_session(root);
        return Vec::new();
    }
    vec![SessionEntry {
        name: info.name,
        endpoint: format!("127.0.0.1:{}", info.port),
        pid: info.pid,
        project: info.project,
    }]
}

/// The port of a session's endpoint.
fn endpoint_port(session: &SessionEntry) -> Option<u16> {
    let (_, port) = session.endpoint.rsplit_once(':')?;
    port.parse().ok()
}

/// Sends one request object to an editor session and waits for its reply; on
/// failure the reply is not ok and carries the reason.
pub fn ask_session_value(session: &SessionEntry, request: &Value) -> Reply {
    let Some(port) = endpoint_port(session) else {
        return Reply::failure("the session has no endpoint");
    };
    let mut connection = match Connection::connect(port) {
        Ok(connection) => connection,
        Err(error) => return Reply::failure(format!("could not reach the editor: {error}")),
    };
    if let Err(error) = connection.send_line(&to_line(request)) {
        return Reply::failure(error);
    }
    match connection.read_line() {
        Ok(line) => parse_reply(&line),
        Err(error) => Reply::failure(error),
    }
}

/// Sends one request to an editor session and waits for its reply.
pub fn ask_session(session: &SessionEntry, request: &Request) -> Reply {
    ask_session_value(session, &request.to_value())
}

/// Selects the editor session to attach to: the one named, or any when the
/// name is empty.
pub fn choose_session(root: &Path, wanted: &str) -> Result<SessionEntry, SessionFailure> {
    let sessions = find_sessions(root);
    if sessions.is_empty() {
        return Err(SessionFailure {
            code: "no_session",
            message: "No editor is open on this project".to_owned(),
        });
    }
    sessions
        .into_iter()
        .find(|entry| wanted.is_empty() || entry.name == wanted)
        .ok_or_else(|| SessionFailure {
            code: "no_such_session",
            message: format!("No session here is named {wanted}"),
        })
}
