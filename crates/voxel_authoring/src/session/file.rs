//! The session file an editor publishes in a project's state directory.

use std::fs;
use std::path::{Path, PathBuf};

use voxel_document::{Value, parse_json};
use voxel_project::ensure_state_directory;

use super::message::to_line;

/// The per-project editor state directory under the project root.
const STATE_DIRECTORY: &str = ".voxel-editor";
/// The name of the session file inside the state directory.
const SESSION_FILE: &str = "session.json";

/// Identity and endpoint of a running editor session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInfo {
    /// The session name.
    pub name: String,
    /// The operating system process id of the editor.
    pub pid: u64,
    /// The loopback TCP port the editor listens on.
    pub port: u16,
    /// The project root the editor has open.
    pub project: String,
}

/// The path of the session file inside the project's editor state directory.
pub fn session_path(root: &Path) -> PathBuf {
    root.join(STATE_DIRECTORY).join(SESSION_FILE)
}

/// Reads the session file of a project; none when it is missing, malformed or
/// names port 0.
pub fn read_session(root: &Path) -> Option<SessionInfo> {
    let source = fs::read(session_path(root)).ok()?;
    let parsed = parse_json(&String::from_utf8_lossy(&source)).ok()?;
    let info = SessionInfo {
        name: parsed.string_or_empty("name").to_owned(),
        pid: parsed.number_or("pid", 0.0) as i64 as u64,
        port: parsed.number_or("port", 0.0) as i64 as u16,
        project: parsed.string_or_empty("project").to_owned(),
    };
    (info.port != 0).then_some(info)
}

/// Writes the session file, creating the state directory if needed; true when
/// the file was written completely.
pub fn write_session(root: &Path, info: &SessionInfo) -> bool {
    ensure_state_directory(root);
    let mut out = Value::object();
    out.set("name", Value::text(info.name.as_str()));
    out.set("pid", Value::Number(info.pid as f64));
    out.set("port", Value::Number(f64::from(info.port)));
    out.set("project", Value::text(info.project.as_str()));
    fs::write(session_path(root), to_line(&out)).is_ok()
}

/// Deletes the session file of a project, ignoring any failure.
pub fn remove_session(root: &Path) {
    let _ = fs::remove_file(session_path(root));
}
