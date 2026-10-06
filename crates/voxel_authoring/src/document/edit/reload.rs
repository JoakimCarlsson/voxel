//! Checking an open document against its file and reloading it.

use std::path::Path;
use std::time::SystemTime;

use crate::document::document::Document;
use crate::document::io::load_document;
use crate::document::kind::DocumentChange;

/// Result of checking an open document against its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReloadOutcome {
    /// The file did not change, or there is none.
    Unchanged,
    /// The document was replaced by the file's contents.
    Reloaded,
    /// The file changed but the document has unsaved edits.
    Conflict,
    /// The file changed and could not be loaded.
    Failed,
}

/// The outcome of a reload with the status line for the user, empty when
/// nothing changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reload {
    /// What happened.
    pub outcome: ReloadOutcome,
    /// The status line.
    pub message: String,
}

/// Whether a file's modification time differs from the one recorded when it was
/// opened; empty paths, missing files and an unknown (epoch) time are
/// unchanged.
pub fn changed_on_disk(path: &Path, opened_at: SystemTime) -> bool {
    if path.as_os_str().is_empty() || opened_at == SystemTime::UNIX_EPOCH {
        return false;
    }
    if !path.exists() {
        return false;
    }
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|stamp| stamp != opened_at)
}

/// Reloads a document whose file changed on disk, keeping the selection, unless
/// it has unsaved edits.
pub fn reload_document(document: &mut Document) -> Reload {
    let unchanged = Reload {
        outcome: ReloadOutcome::Unchanged,
        message: String::new(),
    };
    let path = document.path().to_path_buf();
    if path.as_os_str().is_empty() || !path.exists() {
        return unchanged;
    }
    if !changed_on_disk(&path, document.saved_at()) {
        return unchanged;
    }
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    if document.modified() {
        return Reload {
            outcome: ReloadOutcome::Conflict,
            message: format!(
                "{name} changed on disk and has unsaved edits; save it somewhere else or close it to take the new one"
            ),
        };
    }
    match load_document(&path) {
        Ok(mut fresh) => {
            fresh.set_saved_at(
                std::fs::metadata(&path)
                    .and_then(|metadata| metadata.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH),
            );
            let selected = document.selection().nodes().to_vec();
            *document = fresh;
            for node in selected {
                document.selection_mut().add(node);
            }
            let content = document.content().clone();
            document.selection_mut().retain_valid(&content);
            document.note_change(DocumentChange::Structure);
            Reload {
                outcome: ReloadOutcome::Reloaded,
                message: format!("Reloaded {name}"),
            }
        }
        Err(problem) => Reload {
            outcome: ReloadOutcome::Failed,
            message: format!("Could not reload {name}: {problem}"),
        },
    }
}
