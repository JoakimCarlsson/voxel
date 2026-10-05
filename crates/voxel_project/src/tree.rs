//! The listing of a project directory, kept current by a directory watch.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use voxel_platform::watch::{Change, Watch};

use crate::coalesce::{Coalescer, TreeChange, TreeChangeKind};
use crate::kind::{
    EntryKind, entry_kind_of, is_ignored_directory, is_ignored_relative, is_meta_path,
};

/// A file or folder of a project by its path relative to the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The path below the root, with forward slashes.
    pub relative: String,
    /// The classification of the entry.
    pub kind: EntryKind,
}

/// A scanned listing of a project directory kept current by a directory watch.
#[derive(Debug)]
pub struct ProjectTree {
    /// The scanned root; empty before one is set.
    root: PathBuf,
    /// Every file under the root, sorted.
    files: Vec<Entry>,
    /// Every folder under the root, sorted.
    folders: Vec<Entry>,
    /// The watch, while one runs.
    watch: Option<Watch>,
    /// Merges the watch's events.
    coalescer: Coalescer,
    /// The reference of the coalescer's clock.
    epoch: Instant,
}

impl Default for ProjectTree {
    /// An empty tree with no root.
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            files: Vec::new(),
            folders: Vec::new(),
            watch: None,
            coalescer: Coalescer::default(),
            epoch: Instant::now(),
        }
    }
}

/// Sorts entries by relative path.
fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| a.relative.cmp(&b.relative));
}

/// Tells whether a relative path lies strictly inside a folder.
fn under(relative: &str, folder: &str) -> bool {
    relative.len() > folder.len()
        && relative.starts_with(folder)
        && relative.as_bytes().get(folder.len()) == Some(&b'/')
}

/// Appends a name to a relative path.
fn child_relative(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

impl ProjectTree {
    /// Creates an empty tree with no root.
    pub fn new() -> Self {
        Self::default()
    }

    /// Scans a new root and starts watching it; does nothing when the root is
    /// unchanged.
    pub fn set_root(&mut self, root: PathBuf) {
        if !self.root.as_os_str().is_empty() && self.root == root {
            return;
        }
        self.watch = None;
        self.coalescer.clear();
        self.root = root;
        self.scan();
        if self.root.as_os_str().is_empty() {
            return;
        }
        self.watch = Watch::start(&self.root, |relative: &str| !is_ignored_relative(relative)).ok();
    }

    /// The scanned root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Every file under the root, sorted.
    pub fn files(&self) -> &[Entry] {
        &self.files
    }

    /// Every folder under the root, sorted.
    pub fn folders(&self) -> &[Entry] {
        &self.folders
    }

    /// Tells whether the directory watch is active.
    pub fn watching(&self) -> bool {
        self.watch.as_ref().is_some_and(Watch::active)
    }

    /// Rebuilds the listing from disk, skipping ignored directories and metadata
    /// sidecars.
    pub fn scan(&mut self) {
        self.files.clear();
        self.folders.clear();
        if self.root.as_os_str().is_empty() || !self.root.is_dir() {
            return;
        }
        let mut files = Vec::new();
        let mut folders = Vec::new();
        Self::scan_directory(&self.root, "", &mut files, &mut folders);
        sort_entries(&mut files);
        sort_entries(&mut folders);
        self.files = files;
        self.folders = folders;
    }

    /// Lists one directory and, below it, every directory that is not ignored or
    /// a link.
    fn scan_directory(
        directory: &Path,
        relative: &str,
        files: &mut Vec<Entry>,
        folders: &mut Vec<Entry>,
    ) {
        let Ok(listing) = fs::read_dir(directory) else {
            return;
        };
        for entry in listing.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
            let Ok(metadata) = fs::metadata(&path) else {
                continue;
            };
            let child = child_relative(relative, &name);
            if metadata.is_dir() {
                if is_ignored_directory(&name) {
                    continue;
                }
                folders.push(Entry {
                    relative: child.clone(),
                    kind: EntryKind::Folder,
                });
                if !is_link {
                    Self::scan_directory(&path, &child, files, folders);
                }
            } else if metadata.is_file() && !is_meta_path(&path) {
                files.push(Entry {
                    relative: child,
                    kind: entry_kind_of(&path),
                });
            }
        }
    }

    /// Adds a file or folder to the lists unless it is already known or is a
    /// sidecar.
    fn insert(&mut self, absolute: &Path, relative: &str) {
        if absolute.is_dir() {
            if self.folders.iter().any(|entry| entry.relative == relative) {
                return;
            }
            self.folders.push(Entry {
                relative: relative.to_owned(),
                kind: EntryKind::Folder,
            });
            sort_entries(&mut self.folders);
            return;
        }
        if is_meta_path(absolute) || self.files.iter().any(|entry| entry.relative == relative) {
            return;
        }
        self.files.push(Entry {
            relative: relative.to_owned(),
            kind: entry_kind_of(absolute),
        });
        sort_entries(&mut self.files);
    }

    /// Removes an entry and everything beneath it from the lists.
    fn erase(&mut self, relative: &str) {
        let gone = |entry: &Entry| entry.relative == relative || under(&entry.relative, relative);
        self.files.retain(|entry| !gone(entry));
        self.folders.retain(|entry| !gone(entry));
    }

    /// Applies a coalesced change to the lists and fills in its final kind and
    /// entry kind; it becomes a removal when the path no longer exists.
    fn apply(&mut self, change: &mut TreeChange) {
        let absolute = self.root.join(&change.relative);
        if change.kind == TreeChangeKind::Removed || !absolute.exists() {
            change.kind = TreeChangeKind::Removed;
            change.entry_kind = self
                .files
                .iter()
                .find(|entry| entry.relative == change.relative)
                .map_or_else(|| entry_kind_of(&absolute), |entry| entry.kind);
            self.erase(&change.relative);
            return;
        }
        if change.kind == TreeChangeKind::Created {
            self.insert(&absolute, &change.relative);
        }
        change.entry_kind = if absolute.is_dir() {
            EntryKind::Folder
        } else {
            entry_kind_of(&absolute)
        };
    }

    /// The milliseconds since the tree was made, the clock of the coalescer.
    fn now(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Returns the changes ready since the last call, already applied to the
    /// listing.
    pub fn take_changes(&mut self) -> Vec<TreeChange> {
        let Some(watch) = self.watch.as_ref() else {
            return Vec::new();
        };
        if !watch.active() {
            self.watch = None;
            self.coalescer.clear();
            self.scan();
            return vec![TreeChange::rescanned()];
        }
        let mut raw: Vec<Change> = Vec::new();
        watch.drain(&mut raw);
        let now = self.now();
        for change in &raw {
            self.coalescer.push(change, now);
        }
        let mut ready = self.coalescer.take_ready(now);
        for change in &mut ready {
            if change.kind == TreeChangeKind::Rescanned {
                self.scan();
                return vec![TreeChange::rescanned()];
            }
            self.apply(change);
        }
        ready
    }
}
