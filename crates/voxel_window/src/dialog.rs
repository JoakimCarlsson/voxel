//! File dialogs and the handle that delivers their answer.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use crate::window::Window;

/// A named file pattern in a dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFilter {
    /// What the filter is called, such as `Scenes`.
    pub name: String,
    /// File extensions without the dot, such as `scene`; empty matches every file.
    pub extensions: Vec<String>,
}

impl FileFilter {
    /// Builds a filter from a pattern list such as `scene;prefab`, which is how
    /// the engine writes them. A `*` anywhere makes the filter match everything.
    pub fn from_pattern(name: &str, pattern: &str) -> Self {
        let extensions: Vec<String> = pattern
            .split(';')
            .map(|part| part.trim().trim_start_matches("*.").trim_start_matches('.'))
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        let everything = extensions.iter().any(|part| part == "*");
        Self {
            name: name.to_owned(),
            extensions: if everything { Vec::new() } else { extensions },
        }
    }
}

/// What a dialog asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    /// Pick existing files.
    OpenFile,
    /// Pick a path to save to.
    SaveFile,
    /// Pick existing folders.
    OpenFolder,
}

impl DialogKind {
    /// The kind with this number by stable discriminant.
    pub fn from_id(id: u32) -> Option<Self> {
        match id {
            0 => Some(Self::OpenFile),
            1 => Some(Self::SaveFile),
            2 => Some(Self::OpenFolder),
            _ => None,
        }
    }
}

/// Configuration of a file dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDialog {
    /// The dialog title.
    pub title: String,
    /// The directory the dialog starts in; empty leaves the choice to the platform.
    pub directory: PathBuf,
    /// The patterns the user may pick from; empty shows every file.
    pub filters: Vec<FileFilter>,
    /// Whether the user may choose several paths.
    pub allow_many: bool,
}

/// A dialog that has not been answered yet.
#[derive(Debug)]
pub struct PendingDialog {
    /// Where the chosen paths arrive, until they have been taken.
    receiver: Option<Receiver<Vec<PathBuf>>>,
}

impl PendingDialog {
    /// Takes the chosen paths once the dialog is closed, empty when it was
    /// cancelled, and `None` while it is still open or after the answer was taken.
    pub fn poll(&mut self) -> Option<Vec<PathBuf>> {
        let receiver = self.receiver.as_ref()?;
        let answer = match receiver.try_recv() {
            Ok(paths) => paths,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Vec::new(),
        };
        self.receiver = None;
        Some(answer)
    }
}

/// Builds the rfd dialog a configuration describes, parented to a window.
fn configured_dialog(dialog: &FileDialog, parent: Option<&Window>) -> rfd::FileDialog {
    let mut builder = rfd::FileDialog::new().set_title(dialog.title.clone());
    if !dialog.directory.as_os_str().is_empty() {
        builder = builder.set_directory(&dialog.directory);
    }
    for filter in dialog
        .filters
        .iter()
        .filter(|filter| !filter.extensions.is_empty())
    {
        builder = builder.add_filter(filter.name.clone(), &filter.extensions);
    }
    if let Some(parent) = parent {
        builder = builder.set_parent(parent);
    }
    builder
}

/// Shows the dialog of a kind and returns what the user picked.
fn run_dialog(kind: DialogKind, many: bool, builder: rfd::FileDialog) -> Vec<PathBuf> {
    match (kind, many) {
        (DialogKind::OpenFile, true) => builder.pick_files().unwrap_or_default(),
        (DialogKind::OpenFile, false) => builder.pick_file().into_iter().collect(),
        (DialogKind::SaveFile, _) => builder.save_file().into_iter().collect(),
        (DialogKind::OpenFolder, true) => builder.pick_folders().unwrap_or_default(),
        (DialogKind::OpenFolder, false) => builder.pick_folder().into_iter().collect(),
    }
}

/// Shows a dialog on its own thread; the answer arrives through the handle.
pub fn show_dialog(
    kind: DialogKind,
    dialog: &FileDialog,
    parent: Option<&Window>,
) -> PendingDialog {
    let (sender, receiver) = channel();
    let builder = configured_dialog(dialog, parent);
    let many = dialog.allow_many;
    thread::spawn(move || {
        let _ = sender.send(run_dialog(kind, many, builder));
    });
    PendingDialog {
        receiver: Some(receiver),
    }
}
