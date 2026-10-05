//! Directory watching on a platform with no backend.

use std::path::Path;

use super::{Change, Error, Filter};

/// A backend that never starts.
#[derive(Debug)]
pub(super) struct Backend;

impl Backend {
    /// Fails: this platform cannot watch directories.
    pub(super) fn start(_root: &Path, _filter: Filter) -> Result<Self, Error> {
        Err(Error::Unsupported)
    }

    /// Reports an inactive watcher.
    pub(super) fn active(&self) -> bool {
        false
    }

    /// Delivers nothing.
    pub(super) fn drain(&self, _out: &mut Vec<Change>) {}
}
