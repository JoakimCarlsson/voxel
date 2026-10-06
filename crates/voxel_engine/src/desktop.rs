//! What a game asks of the desktop: the window it runs in, the mouse and the
//! cursor, the clipboard, file dialogs, the render resolution, and the files
//! and processes of the operating system.
//!
//! The functions act on the window of the running engine, which the engine binds
//! for the length of a run on the main thread, as the engine's did. Without
//! a window, which is a headless run or a call before or after the run, they do
//! nothing and answer the empty value.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use voxel_window::{DialogKind, PendingDialog, Window, show_dialog};

pub use voxel_window::{
    CursorShape, DisplayMode, DisplaySize, FileDialog, FileFilter, Process, ProcessConfig,
    WindowRect, clipboard_text, executable_path, open_path, preference_directory, reveal_path,
    set_clipboard_text,
};

/// Called with the paths a dialog's user chose, none when the dialog was
/// cancelled.
pub type DialogCallback = Box<dyn FnOnce(&[PathBuf])>;

/// How the mouse cursor is presented and constrained.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MouseMode {
    /// Shown and free.
    #[default]
    Visible,
    /// Hidden and held in place, so that movement arrives as relative motion.
    Captured,
    /// Shown and kept inside the window.
    Confined,
}

/// A dialog that has been shown and whose answer has not been delivered.
struct Waiting {
    /// The dialog.
    dialog: PendingDialog,
    /// What the answer is handed to.
    callback: DialogCallback,
}

/// The desktop state of a run.
struct DesktopState {
    /// The window of the run, none headless.
    window: Option<Arc<Window>>,
    /// Dialogs shown and not yet answered.
    waiting: Vec<Waiting>,
    /// The display mode last applied.
    display_mode: DisplayMode,
    /// The resolution scenes render at; zero in either dimension is the window's.
    render_resolution: DisplaySize,
    /// The mouse mode the game wants.
    mouse_mode: MouseMode,
}

thread_local! {
    /// The desktop state of the thread that runs the engine.
    static STATE: RefCell<DesktopState> = const {
        RefCell::new(DesktopState {
            window: None,
            waiting: Vec::new(),
            display_mode: DisplayMode::Windowed,
            render_resolution: DisplaySize { width: 0, height: 0 },
            mouse_mode: MouseMode::Visible,
        })
    };
}

/// Runs `action` on the desktop state.
fn with_state<R>(action: impl FnOnce(&mut DesktopState) -> R) -> R {
    STATE.with(|state| action(&mut state.borrow_mut()))
}

/// Runs `action` on the bound window, or answers `fallback` without one.
fn with_window<R>(fallback: R, action: impl FnOnce(&Window) -> R) -> R {
    let window = with_state(|state| state.window.clone());
    window.map_or(fallback, |window| action(&window))
}

/// Binds the window of a run, or forgets it.
pub(crate) fn bind_window(window: Option<Arc<Window>>) {
    with_state(|state| state.window = window);
}

/// Forgets the window and every dialog still waiting for an answer, and puts
/// the state a game set back to its defaults.
pub(crate) fn release() {
    with_state(|state| {
        state.window = None;
        state.waiting.clear();
        state.display_mode = DisplayMode::Windowed;
        state.render_resolution = DisplaySize::default();
        state.mouse_mode = MouseMode::Visible;
    });
}

/// Delivers the answers of the dialogs that closed, on the calling thread.
pub(crate) fn pump_dialogs() {
    let waiting = with_state(|state| std::mem::take(&mut state.waiting));
    let mut still_open = Vec::new();
    let mut answered = Vec::new();
    for mut entry in waiting {
        match entry.dialog.poll() {
            Some(paths) => answered.push((entry.callback, paths)),
            None => still_open.push(entry),
        }
    }
    with_state(|state| {
        still_open.append(&mut state.waiting);
        state.waiting = still_open;
    });
    for (callback, paths) in answered {
        callback(&paths);
    }
}

/// Shows a dialog of a kind and queues its callback.
fn show(kind: DialogKind, dialog: &FileDialog, callback: DialogCallback) {
    let window = with_state(|state| state.window.clone());
    let pending = show_dialog(kind, dialog, window.as_deref());
    with_state(|state| {
        state.waiting.push(Waiting {
            dialog: pending,
            callback,
        });
    });
}

/// Shows an open file dialog; the callback gets the chosen paths on a later
/// frame.
pub fn show_open_file_dialog(dialog: &FileDialog, result: impl FnOnce(&[PathBuf]) + 'static) {
    show(DialogKind::OpenFile, dialog, Box::new(result));
}

/// Shows a save file dialog; the callback gets the chosen path on a later
/// frame.
pub fn show_save_file_dialog(dialog: &FileDialog, result: impl FnOnce(&[PathBuf]) + 'static) {
    show(DialogKind::SaveFile, dialog, Box::new(result));
}

/// Shows a folder picker; the callback gets the chosen folder on a later frame.
pub fn show_open_folder_dialog(dialog: &FileDialog, result: impl FnOnce(&[PathBuf]) + 'static) {
    show(DialogKind::OpenFolder, dialog, Box::new(result));
}

/// Sets the appearance of the mouse cursor over the window.
pub fn set_cursor_shape(shape: CursorShape) {
    with_window((), |window| window.set_cursor_shape(shape));
}

/// Asks for a mouse mode, which the engine applies at the start of the next
/// frame.
pub fn set_mouse_mode(mode: MouseMode) {
    with_state(|state| state.mouse_mode = mode);
}

/// The mouse mode the game asked for.
pub fn mouse_mode() -> MouseMode {
    with_state(|state| state.mouse_mode)
}

/// Whether the window has input focus.
pub fn window_focused() -> bool {
    with_window(false, Window::is_focused)
}

/// Raises the window above others and gives it focus.
pub fn raise_window() {
    with_window((), Window::raise);
}

/// The native window handle: the X11 window id or the Win32 handle; zero where
/// there is none.
pub fn window_handle() -> u64 {
    with_window(0, Window::native_handle)
}

/// Asks the main loop to quit.
pub fn request_quit() {
    with_window((), Window::request_quit);
}

/// Sets the window title.
pub fn set_window_title(title: &str) {
    with_window((), |window| window.set_title(title));
}

/// Changes the window mode and size. Returns whether the platform applied it.
pub fn set_display_mode(mode: DisplayMode, size: DisplaySize) -> bool {
    let applied = with_window(false, |window| window.set_display_mode(mode, size).is_ok());
    if applied {
        with_state(|state| state.display_mode = mode);
    }
    applied
}

/// The display mode last applied.
pub fn display_mode() -> DisplayMode {
    with_state(|state| state.display_mode)
}

/// Sets the resolution scenes render at, independent of the window size. A
/// zero in either dimension renders at the window's size.
pub fn set_render_resolution(size: DisplaySize) {
    with_state(|state| state.render_resolution = size);
}

/// The resolution scenes render at, zero for the window's size.
pub fn render_resolution() -> DisplaySize {
    with_state(|state| state.render_resolution)
}

/// The window's drawable size in pixels, zero without a window.
pub fn window_size() -> DisplaySize {
    with_window(DisplaySize::default(), |window| {
        let (width, height) = window.pixel_size();
        DisplaySize { width, height }
    })
}

/// The size of the display holding the window, zero without one.
pub fn desktop_size() -> DisplaySize {
    with_window(DisplaySize::default(), Window::desktop_size)
}

/// The display's content scale, one without a window.
pub fn display_scale() -> f32 {
    with_window(1.0, Window::scale_factor)
}

/// Whether another process's window can be embedded in the window.
pub fn embedding_supported() -> bool {
    with_window(false, Window::embedding_supported)
}

/// Parks the top-level window of a process over a region of the window,
/// leaving the cutouts uncovered. Returns whether it was placed.
pub fn place_embedded_window(
    process_id: u64,
    rect: WindowRect,
    visible: bool,
    cutouts: &[WindowRect],
) -> bool {
    with_window(false, |window| {
        window
            .place_embedded_window(process_id, rect, visible, cutouts)
            .is_ok()
    })
}

/// Forgets the window of a process placed with [`place_embedded_window`].
pub fn release_embedded_window(process_id: u64) {
    with_window((), |window| window.release_embedded_window(process_id));
}
