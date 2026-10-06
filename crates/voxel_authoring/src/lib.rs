//! Authoring: what the command-line front end and the editor share.
//!
//! Owns the open document with its history and selection, the commands that
//! edit it, the editing rules over components, prefab overrides and nodes, the
//! component registry documents are checked against, and the session protocol
//! an attached editor serves.
//!
//! Nothing here knows a window, a device, an engine object, the editor or the
//! command line. Preview and camera behaviour belong to the editor.
//!
//! Modules:
//!
//! - `document`: documents, commands, history, selection and editing rules
//! - `paths`: path arithmetic with the semantics of `std::filesystem`
//! - `registry`: the component schemas of the engine and of a project's game
//! - `session`: the session file, discovery and the line protocol

pub mod document;
pub mod paths;
pub mod registry;
pub mod session;
