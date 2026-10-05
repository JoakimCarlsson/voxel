//! Recursive directory watching.
//!
//! [`Watch::start`] watches a directory tree and queues the changes its filter
//! accepts until [`Watch::drain`] moves them out in arrival order. A watcher
//! that loses events (queue overflow, a rescan request, a backend error or the
//! removal of the root) reports it as one [`ChangeKind::Overflow`] change in
//! place of the queue, so a caller knows to rescan.

#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
mod notify;
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod null;

#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
use self::notify as backend;
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
use self::null as backend;

use std::fmt;
use std::path::{Path, PathBuf};

/// Selects which relative paths are reported; returns true for a path of
/// interest.
pub type Filter = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// What happened to a watched path. [`ChangeKind::Overflow`] means events were
/// lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// The path appeared, or was renamed to.
    Created,
    /// The path's content or metadata changed.
    Modified,
    /// The path disappeared, or was renamed from.
    Removed,
    /// Events were lost; the path is empty and everything may have changed.
    Overflow,
}

/// One unfiltered file system change, relative to the watched root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The path below the root, with forward slashes; empty for an overflow.
    pub relative: String,
    /// What happened to it.
    pub kind: ChangeKind,
}

/// Why a directory could not be watched.
#[derive(Debug)]
pub enum Error {
    /// The root is empty or not a directory.
    NotDirectory(PathBuf),
    /// This platform has no directory watching backend.
    Unsupported,
    /// The backend refused to start the watch.
    Backend(String),
}

impl fmt::Display for Error {
    /// Writes the description.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotDirectory(path) => write!(formatter, "{} is not a directory", path.display()),
            Self::Unsupported => {
                formatter.write_str("directory watching is not supported on this platform")
            }
            Self::Backend(message) => write!(formatter, "could not watch the directory: {message}"),
        }
    }
}

impl std::error::Error for Error {}

/// A recursive directory watcher that queues changes until drained.
#[derive(Debug)]
pub struct Watch {
    /// The backend that delivers changes.
    inner: backend::Backend,
}

impl Watch {
    /// Starts watching `root` and everything below it.
    ///
    /// # Errors
    ///
    /// [`Error::NotDirectory`] when `root` is empty or not a directory,
    /// [`Error::Unsupported`] where the platform has no backend and
    /// [`Error::Backend`] when the backend cannot start.
    pub fn start(
        root: &Path,
        filter: impl Fn(&str) -> bool + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        if root.as_os_str().is_empty() || !root.is_dir() {
            return Err(Error::NotDirectory(root.to_path_buf()));
        }
        Ok(Self {
            inner: backend::Backend::start(root, Box::new(filter))?,
        })
    }

    /// Reports whether the watcher is running and delivering changes.
    #[must_use]
    pub fn active(&self) -> bool {
        self.inner.active()
    }

    /// Appends all queued changes to `out` in arrival order and empties the
    /// queue; after a loss it appends a single [`ChangeKind::Overflow`] instead.
    pub fn drain(&self, out: &mut Vec<Change>) {
        self.inner.drain(out);
    }
}
