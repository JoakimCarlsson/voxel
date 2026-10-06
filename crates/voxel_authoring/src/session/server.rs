//! The editor's side of the session protocol: advertising a session and
//! answering the requests of attached clients against the open documents.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use voxel_document::Value;

use super::file::{SessionInfo, remove_session, write_session};
use super::message::{NOT_ACCEPTING, Request, SessionHost, accept, refuse, serve_pending};
use super::socket::Listener;
use crate::document::command::Command;
use crate::document::io::{load_document, read_document_text};
use crate::document::kind::document_extension;
use crate::document::list::DocumentList;
use crate::paths::{generic, lexically_normal};
use voxel_document::Guid;

/// The label an applied edit gets when the request names none.
const DEFAULT_LABEL: &str = "Edit";

/// What the editor supplies to its session server.
pub trait ServerEvents {
    /// Brings the editor window to the front.
    fn raise_window(&mut self);
    /// Reports an informational message to the console.
    fn info(&mut self, message: &str);
    /// Reports a warning to the console.
    fn warning(&mut self, message: &str);
}

/// The last component of a path as text with forward slashes.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// The modification time of a file, the epoch when unknown.
fn modified_at(path: &Path) -> SystemTime {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Advertises an editor session and serves attached clients.
#[derive(Debug)]
pub struct SessionServer {
    /// The listener, while the session is advertised.
    listener: Option<Listener>,
    /// The project root the session file was written for; empty when stopped.
    root: PathBuf,
    /// The session name; empty when stopped.
    name: String,
    /// Whether attached sessions are accepted.
    allowed: bool,
    /// The number of connections answered since the last start.
    served: usize,
}

impl Default for SessionServer {
    /// A stopped server that accepts attached sessions.
    fn default() -> Self {
        Self {
            listener: None,
            root: PathBuf::new(),
            name: String::new(),
            allowed: true,
            served: 0,
        }
    }
}

impl Drop for SessionServer {
    /// Stops the server.
    fn drop(&mut self) {
        self.stop();
    }
}

impl SessionServer {
    /// Starts listening and publishes the session file for a project; does
    /// nothing when the root is empty or sessions are not allowed.
    pub fn start(&mut self, root: &Path, events: &mut dyn ServerEvents) {
        self.stop();
        if root.as_os_str().is_empty() || !self.allowed {
            return;
        }
        let listener = match Listener::listen() {
            Ok(listener) => listener,
            Err(error) => {
                events.warning(&format!("Could not advertise this session: {error}"));
                return;
            }
        };
        let pid = u64::from(std::process::id());
        let name = format!("{}-{pid}", file_name(root));
        let info = SessionInfo {
            name: name.clone(),
            pid,
            port: listener.port(),
            project: generic(root),
        };
        if !write_session(root, &info) {
            events.warning("Could not write the session file");
            return;
        }
        events.info(&format!("Session {name} on 127.0.0.1:{}", listener.port()));
        self.root = root.to_path_buf();
        self.name = name;
        self.listener = Some(listener);
    }

    /// Removes the session file and stops listening.
    pub fn stop(&mut self) {
        if !self.root.as_os_str().is_empty() {
            remove_session(&self.root);
            self.root = PathBuf::new();
        }
        self.listener = None;
        self.name.clear();
        self.served = 0;
    }

    /// Chooses whether attached sessions are accepted; it takes effect for the
    /// next start, and requests are refused while it is off.
    pub fn set_allowed(&mut self, allowed: bool) {
        self.allowed = allowed;
    }

    /// Whether attached sessions are accepted.
    pub const fn allowed(&self) -> bool {
        self.allowed
    }

    /// Whether the server is listening.
    pub const fn listening(&self) -> bool {
        self.listener.is_some()
    }

    /// The listening port, 0 when not listening.
    pub fn port(&self) -> u16 {
        self.listener.as_ref().map_or(0, Listener::port)
    }

    /// The session name, empty when not started.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The number of connections answered since the last start.
    pub const fn served(&self) -> usize {
        self.served
    }

    /// Answers every pending connection against the open documents.
    pub fn poll(
        &mut self,
        documents: &mut DocumentList,
        asset_root: &Path,
        events: &mut dyn ServerEvents,
    ) {
        let Some(listener) = &self.listener else {
            return;
        };
        let mut handler = Handler {
            documents,
            asset_root,
            events,
            name: &self.name,
            root: &self.root,
            allowed: self.allowed,
        };
        self.served += serve_pending(listener, &mut handler);
    }
}

/// Answers the requests of one poll.
struct Handler<'a> {
    /// The open documents.
    documents: &'a mut DocumentList,
    /// The directory documents are addressed relative to.
    asset_root: &'a Path,
    /// The editor's callbacks.
    events: &'a mut dyn ServerEvents,
    /// The session name.
    name: &'a str,
    /// The project root.
    root: &'a Path,
    /// Whether attached sessions are accepted.
    allowed: bool,
}

impl SessionHost for Handler<'_> {
    /// Answers one request in the order the protocol defines.
    fn handle(&mut self, request: &Request) -> Value {
        if !self.allowed {
            return refuse(NOT_ACCEPTING);
        }
        match request {
            Request::Focus => self.focus(),
            Request::Hello => self.hello(),
            Request::Document { .. } | Request::Apply { .. } => self.document(request),
            other => self.current_document(other),
        }
    }
}

impl Handler<'_> {
    /// Raises the window and answers with the session name.
    fn focus(&mut self) -> Value {
        self.events.raise_window();
        let mut out = Value::object();
        out.set("name", Value::text(self.name));
        accept(out)
    }

    /// Answers with the session name, project and open document paths.
    fn hello(&self) -> Value {
        let mut out = Value::object();
        out.set("name", Value::text(self.name));
        out.set("project", Value::text(generic(self.root)));
        let mut open = Value::array();
        for document in self.documents.documents() {
            open.push(Value::text(generic(document.path())));
        }
        out.set("documents", open);
        accept(out)
    }

    /// Finds the document at a path, opening it from disk when it is not open;
    /// the refusal text when it cannot be opened.
    fn open(&mut self, relative: &str, path: &Path) -> Result<usize, String> {
        if let Some(index) = self.documents.find(path) {
            return Ok(index);
        }
        if !path.exists() {
            return Err(format!("{relative} does not exist"));
        }
        let mut opened = load_document(path)?;
        opened.set_saved_at(modified_at(path));
        let index = self.documents.add(opened);
        self.events
            .info(&format!("Opened {relative} for an attached session"));
        Ok(index)
    }

    /// Answers a document or apply request.
    fn document(&mut self, request: &Request) -> Value {
        let relative = match request.document_path() {
            Ok(relative) => relative.to_owned(),
            Err(message) => return refuse(message),
        };
        let path = lexically_normal(&self.asset_root.join(&relative));
        let index = match self.open(&relative, &path) {
            Ok(index) => index,
            Err(message) => return refuse(message),
        };
        match request {
            Request::Apply { label, text, .. } => self.apply(index, &relative, label, text),
            _ => self.fetch(index, &relative),
        }
    }

    /// Answers with the path, kind and text of an open document.
    fn fetch(&self, index: usize, relative: &str) -> Value {
        let Some(document) = self.documents.at(index) else {
            return refuse(format!("{relative} does not exist"));
        };
        let mut out = Value::object();
        out.set("path", Value::text(relative));
        out.set(
            "kind",
            Value::text(document_extension(document.kind()).trim_start_matches('.')),
        );
        out.set("text", Value::text(document.text()));
        accept(out)
    }

    /// Replaces an open document's state with text as one undo entry.
    fn apply(&mut self, index: usize, relative: &str, label: &str, text: &str) -> Value {
        let Some(document) = self.documents.at_mut(index) else {
            return refuse(format!("{relative} does not exist"));
        };
        let next = match read_document_text(document.kind(), text, document.settings()) {
            Ok(next) => next,
            Err(message) => return refuse(message),
        };
        let name = if label.is_empty() {
            DEFAULT_LABEL
        } else {
            label
        };
        document.apply(Command::replace_state(next, name, Guid::NONE));
        self.documents.set_current(index);
        self.events.info(&format!("{label} from {}", self.name));
        let mut out = Value::object();
        out.set("path", Value::text(relative));
        out.set("label", Value::text(label));
        accept(out)
    }

    /// Answers the requests that act on the current document.
    fn current_document(&mut self, request: &Request) -> Value {
        let Some(document) = self.documents.current_mut() else {
            return refuse("this editor has no document open");
        };
        match request {
            Request::Undo | Request::Redo => {
                let undo = matches!(request, Request::Undo);
                let history = document.history();
                let can = if undo {
                    history.can_undo()
                } else {
                    history.can_redo()
                };
                if !can {
                    return refuse(format!("there is nothing to {}", request.name()));
                }
                let entry = if undo {
                    history.undo_name()
                } else {
                    history.redo_name()
                }
                .to_owned();
                if undo {
                    document.undo();
                } else {
                    document.redo();
                }
                let mut out = Value::object();
                out.set("entry", Value::text(entry));
                out.set("document", Value::text(file_name(document.path())));
                accept(out)
            }
            Request::History => {
                let mut row = Value::object();
                row.set("document", Value::text(file_name(document.path())));
                row.set("depth", Value::Number(document.history().depth() as f64));
                row.set("undo", Value::text(document.history().undo_name()));
                row.set("redo", Value::text(document.history().redo_name()));
                row.set("modified", Value::Bool(document.modified()));
                let mut out = Value::array();
                out.push(row);
                accept(out)
            }
            other => refuse(format!("this editor does not answer {}", other.name())),
        }
    }
}
