//! The session server of the authoring call: starting, stopping and polling
//! the server that lets the command line attach to the editor, and a client call
//! for callers that need to talk to a session.
//!
//! The server's callbacks cannot cross the boundary, so each call that can
//! raise one answers with the events it raised, in order, for the caller to
//! act on.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use voxel_authoring::session::{
    ServerEvents, SessionEntry, SessionServer, ask_session_value, to_line,
};
use voxel_document::parse_json;

use super::authoring::{list_of, lock_synced};
use super::registry::Registry;
use super::wire::{Reader, Writer};

/// Starts listening and publishes the session file.
const OP_SERVER_START: u32 = 80;
/// Stops listening and removes the session file.
const OP_SERVER_STOP: u32 = 81;
/// Chooses whether attached edits are accepted.
const OP_SERVER_SET_ALLOWED: u32 = 82;
/// Describes the server.
const OP_SERVER_STATE: u32 = 83;
/// Answers the pending requests against the open documents.
const OP_SERVER_POLL: u32 = 84;
/// Sends one request to a session and waits for its reply.
const OP_SESSION_ASK: u32 = 85;

/// The wire code of an event that raises the window.
const EVENT_RAISE_WINDOW: u8 = 0;
/// The wire code of an informational message.
const EVENT_INFO: u8 = 1;
/// The wire code of a warning.
const EVENT_WARNING: u8 = 2;

/// The live session servers.
static SERVERS: Registry<Mutex<SessionServer>> = Registry::new();

/// The events a server raised during one call.
#[derive(Default)]
struct Events {
    /// The wire code and text of each event in order.
    raised: Vec<(u8, String)>,
    /// Whether a poll answered any request.
    served_changed: bool,
}

impl ServerEvents for Events {
    /// Records a request to raise the window.
    fn raise_window(&mut self) {
        self.raised.push((EVENT_RAISE_WINDOW, String::new()));
    }

    /// Records an informational message.
    fn info(&mut self, message: &str) {
        self.raised.push((EVENT_INFO, message.to_owned()));
    }

    /// Records a warning.
    fn warning(&mut self, message: &str) {
        self.raised.push((EVENT_WARNING, message.to_owned()));
    }
}

impl Events {
    /// Appends the events.
    fn put(&self, out: &mut Writer) -> Result<(), String> {
        out.len(self.raised.len())?;
        for (kind, text) in &self.raised {
            out.u8(*kind);
            out.str(text)?;
        }
        Ok(())
    }
}

/// Creates a stopped server and returns its token.
pub(super) fn create_server() -> u64 {
    SERVERS.insert(Mutex::new(SessionServer::default()))
}

/// Drops a server, which stops it.
pub(super) fn close_server(server: u64) {
    SERVERS.remove(server);
}

/// Runs the operations on a server and on sessions.
pub(super) fn dispatch(
    op: u32,
    list: u64,
    subject: u64,
    input: &mut Reader<'_>,
    out: &mut Writer,
) -> Result<bool, String> {
    if !(OP_SERVER_START..=OP_SESSION_ASK).contains(&op) {
        return Ok(false);
    }
    if op == OP_SESSION_ASK {
        ask(input, out)?;
        return Ok(true);
    }
    let server = SERVERS
        .get(subject)
        .ok_or_else(|| "no such session server".to_owned())?;
    let mut server = server.lock().unwrap_or_else(PoisonError::into_inner);
    let mut events = Events::default();
    match op {
        OP_SERVER_START => {
            let root = PathBuf::from(input.str()?);
            server.start(&root, &mut events);
            events.put(out)?;
        }
        OP_SERVER_STOP => server.stop(),
        OP_SERVER_SET_ALLOWED => server.set_allowed(input.bool()?),
        OP_SERVER_STATE => {
            out.bool(server.allowed());
            out.bool(server.listening());
            out.u32(u32::from(server.port()));
            out.str(server.name())?;
            out.u64(server.served() as u64);
        }
        OP_SERVER_POLL => {
            let asset_root = input.str()?;
            poll(&mut server, list, Path::new(&asset_root), &mut events)?;
            out.bool(events.served_changed);
            events.put(out)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Answers the pending requests against a list and reports whether any was
/// served.
fn poll(
    server: &mut SessionServer,
    list: u64,
    asset_root: &Path,
    events: &mut Events,
) -> Result<(), String> {
    let target = list_of(list)?;
    let mut open = lock_synced(&target);
    let before = server.served();
    server.poll(&mut open.list, asset_root, events);
    if server.served() != before {
        open.sync();
        open.touch_all();
        events.served_changed = true;
    }
    Ok(())
}

/// Sends a request to the session on a loopback port and writes whether it
/// was accepted, then the result as one line of JSON or the refusal.
fn ask(input: &mut Reader<'_>, out: &mut Writer) -> Result<(), String> {
    let port = input.u32()?;
    let request = parse_json(&input.str()?)?;
    let session = SessionEntry {
        endpoint: format!("127.0.0.1:{port}"),
        ..SessionEntry::default()
    };
    let reply = ask_session_value(&session, &request);
    out.bool(reply.ok);
    out.str(&if reply.ok {
        to_line(&reply.value)
    } else {
        reply.error
    })
}
