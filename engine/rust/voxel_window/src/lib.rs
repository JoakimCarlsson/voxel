//! The winit window.
//!
//! Owns: the window, its input events as plain data, the cursor, the clipboard,
//! file dialogs, the per-user directories, the file manager and the embedding
//! of another process's window over a region of this one. The crate has no C
//! ABI: `voxel_native` exposes it, and the C++ frame loop owns the event loop by
//! pumping it once per frame with [`EventPump::pump`], never by handing control
//! to winit.
//!
//! Modules:
//!
//! - `config`: window descriptors, display modes, cursor modes and shapes, errors
//! - `event`: the events a pump collects, and the keys, buttons and modifiers in them
//! - `key`: physical keys with stable numbers
//! - `window`: the shared window a renderer can present to
//! - `platform`: the event loop and window creation details of each windowing system
//! - `process`: a child process with its output captured
//! - `pump`: the winit event loop, pumped without blocking
//! - `desktop`: clipboard, directories, file manager and open and save dialogs
//! - `dialog`: dialog configuration and the pending answer
//! - `embedding`: parking another process's window over a rectangle

mod app;
mod config;
mod desktop;
mod dialog;
mod embedding;
mod event;
mod key;
mod platform;
mod process;
mod pump;
mod window;

pub use config::{
    CursorMode, CursorShape, DisplayError, DisplayMode, DisplaySize, EmbedError, WindowDescriptor,
    WindowError, WindowMode, WindowRect,
};
pub use desktop::{
    clipboard_text, executable_path, open_path, preference_directory, reveal_path,
    set_clipboard_text,
};
pub use dialog::{DialogKind, FileDialog, FileFilter, PendingDialog, show_dialog};
pub use event::{Event, EventKind, Modifiers, MouseButton};
pub use key::PhysicalKey;
pub use process::{Process, ProcessConfig};
pub use pump::EventPump;
pub use window::Window;
