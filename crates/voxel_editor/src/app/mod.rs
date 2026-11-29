//! The editor application: actions and shortcuts, settings, the console log,
//! the attached session, the context that holds the open project with the
//! workflows over it, and on top of them the application itself (`editor`), its
//! state and messages, the layout, and the host that runs it in a window or
//! offscreen.

pub mod actions;
pub mod assets;
pub mod console_log;
pub mod context;
pub mod dialogs;
pub mod editor;
pub mod host;
pub mod icons;
pub mod layout;
pub mod menus;
pub mod message;
pub mod options;
pub mod project;
pub mod publish;
pub mod selection_edit;
pub mod session;
pub mod settings;
pub mod shortcuts;
pub mod state;
pub mod status;
pub mod subsystem;
pub mod theme;

#[cfg(test)]
pub(crate) mod tests;
