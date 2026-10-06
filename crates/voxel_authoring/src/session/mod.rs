//! The session protocol of an attached editor: the session file an editor
//! publishes in the project's state directory, the loopback line transport, the
//! messages exchanged and the client that discovers a session and calls it.
//!
//! One request travels on one connection as a single line of JSON, and the
//! reply comes back as a single line: `{"ok":true,"result":...}` or
//! `{"ok":false,"error":"..."}`.

mod client;
mod file;
mod message;
mod process;
mod server;
mod socket;

pub use client::{
    SessionEntry, SessionFailure, ask_session, ask_session_value, choose_session, find_sessions,
};
pub use file::{SessionInfo, read_session, remove_session, session_path, write_session};
pub use message::{
    NOT_ACCEPTING, Reply, Request, SessionHost, UNREADABLE_REQUEST, accept, parse_reply, refuse,
    serve_pending, to_line,
};
pub use process::process_running;
pub use server::{ServerEvents, SessionServer};
pub use socket::{Connection, Listener};
