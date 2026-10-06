//! The lock file that keeps two writing voxel processes out of one project.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use voxel_project::ensure_state_directory;

use crate::output::{ExitCode, Failure};

/// The lock file of a project.
pub fn project_lock_path(root: &Path) -> PathBuf {
    root.join(".voxel-editor").join("voxel.lock")
}

/// The identifier of the running process.
pub fn current_process_id() -> u64 {
    u64::from(std::process::id())
}

/// Whether a process with the identifier is running; zero never is.
pub fn process_alive(id: u64) -> bool {
    voxel_authoring::session::process_running(id)
}

/// Creates a file that must not exist and writes text into it; false when the
/// file exists or cannot be written.
fn create_exclusive(path: &Path, text: &str) -> bool {
    let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(path) else {
        return false;
    };
    file.write_all(text.as_bytes()).is_ok()
}

/// The process identifier stored in a lock file, zero when the file is missing
/// or malformed.
fn read_owner(path: &Path) -> u64 {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(0)
}

/// Holds the lock file while it is alive.
#[derive(Debug, Default)]
pub struct ProjectLock {
    /// The lock file, once acquired.
    path: PathBuf,
    /// Whether this object holds the lock.
    held: bool,
}

impl ProjectLock {
    /// Takes the project's lock, replacing one left by a process that has
    /// exited; a [`ExitCode::Locked`] failure when a live process holds it.
    pub fn acquire(&mut self, root: &Path) -> Option<Failure> {
        ensure_state_directory(root);
        self.path = project_lock_path(root);
        let owner = current_process_id().to_string();
        for _ in 0..2 {
            if create_exclusive(&self.path, &owner) {
                self.held = true;
                return None;
            }
            let holder = read_owner(&self.path);
            if holder == current_process_id() {
                self.held = true;
                return None;
            }
            if process_alive(holder) {
                return Some(Failure::new(
                    ExitCode::Locked,
                    "project_locked",
                    format!("Another voxel (process {holder}) is writing to this project"),
                ));
            }
            let _ = fs::remove_file(&self.path);
        }
        Some(Failure::new(
            ExitCode::Locked,
            "project_locked",
            format!("Could not take the project lock at {}", self.path.display()),
        ))
    }

    /// Removes the lock file if this object holds it.
    pub fn release(&mut self) {
        if self.held {
            let _ = fs::remove_file(&self.path);
            self.held = false;
        }
    }

    /// Whether this object holds the lock.
    pub const fn held(&self) -> bool {
        self.held
    }
}

impl Drop for ProjectLock {
    /// Releases the lock.
    fn drop(&mut self) {
        self.release();
    }
}
