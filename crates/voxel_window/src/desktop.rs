//! Desktop services that do not belong to one window: the clipboard, per-user
//! directories and the file manager.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The clipboard, kept open because some platforms drop what was copied when the
/// handle goes away.
static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

/// Runs a closure on the clipboard, opening it first when needed.
fn with_clipboard<T>(
    action: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Option<T> {
    let mut guard = CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.is_none() {
        *guard = arboard::Clipboard::new().ok();
    }
    action(guard.as_mut()?).ok()
}

/// Reads the clipboard text; empty when the clipboard holds none.
pub fn clipboard_text() -> String {
    with_clipboard(|clipboard| clipboard.get_text()).unwrap_or_default()
}

/// Replaces the clipboard text. Returns whether it was stored.
pub fn set_clipboard_text(text: &str) -> bool {
    with_clipboard(|clipboard| clipboard.set_text(text)).is_some()
}

/// Creates and returns `<data dir>/<organization>/<application>`, or `None`
/// when the platform has no per-user data directory or it cannot be created.
pub fn preference_directory(organization: &str, application: &str) -> Option<PathBuf> {
    let directory = dirs::data_dir()?.join(organization).join(application);
    std::fs::create_dir_all(&directory).ok()?;
    Some(directory)
}

/// The running executable, as the operating system reports it.
pub fn executable_path() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

/// Opens a file or folder with the system default handler without waiting for
/// it. Returns whether it exists and the handler started.
pub fn open_path(path: &Path) -> bool {
    path.exists() && open::that_detached(path).is_ok()
}

/// Shows a path in the file manager: selected in Explorer on Windows, and
/// elsewhere the folder holding it. Returns whether it exists and the file
/// manager started.
pub fn reveal_path(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    reveal_absolute(&path)
}

/// Reveals an existing absolute path in Explorer.
#[cfg(windows)]
fn reveal_absolute(path: &Path) -> bool {
    std::process::Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()
        .is_ok()
}

/// Opens the folder holding an existing absolute path in the file manager.
#[cfg(not(windows))]
fn reveal_absolute(path: &Path) -> bool {
    let folder = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    open::that_detached(folder).is_ok()
}
