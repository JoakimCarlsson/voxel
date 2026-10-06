//! Helpers for tests that touch the file system.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Distinguishes the scratch directories of one process.
static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A directory under the repository's git-ignored `build/scratch` that is
/// removed when dropped.
pub struct ScratchDirectory {
    /// The directory.
    path: PathBuf,
}

impl ScratchDirectory {
    /// Creates a fresh, empty directory whose name starts with `label`.
    pub fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../build/scratch/voxel_editor")
            .join(format!("{label}-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::create_dir_all(&path);
        Self { path }
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDirectory {
    /// Removes the directory and everything in it.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
