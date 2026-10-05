//! The map from asset identities to the paths they live at under a root.

use std::path::PathBuf;

use voxel_document::{Guid, scan_assets};

use crate::kind::asset_extensions;

/// An asset identity and its path relative to the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    /// The asset identity.
    pub id: Guid,
    /// The path relative to the root, with forward slashes.
    pub relative: String,
}

/// Maps asset identities to paths under a root.
#[derive(Debug, Default)]
pub struct AssetIndex {
    /// The directory assets are found under.
    root: PathBuf,
    /// One entry per identity, in scan order.
    entries: Vec<IndexEntry>,
    /// A message for every identity found at a second path.
    duplicates: Vec<String>,
}

impl AssetIndex {
    /// Creates an empty index with no root.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the root and forgets every entry.
    pub fn set_root(&mut self, root: PathBuf) {
        self.root = root;
        self.entries.clear();
        self.duplicates.clear();
    }

    /// The root directory.
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// Walks the root and rebuilds the entries, recording duplicate identities.
    pub fn scan(&mut self) {
        let scan = scan_assets(&self.root, &asset_extensions());
        self.entries = scan
            .entries
            .into_iter()
            .map(|asset| IndexEntry {
                id: asset.id,
                relative: asset.relative,
            })
            .collect();
        self.duplicates = scan.duplicates;
    }

    /// Adds an entry; an unset identity is ignored and an identity already
    /// present at another path is recorded as a duplicate.
    pub fn add(&mut self, id: Guid, relative: String) {
        if !id.valid() {
            return;
        }
        if let Some(entry) = self.entries.iter().find(|entry| entry.id == id) {
            if entry.relative != relative {
                self.duplicates.push(format!(
                    "{} is used by {} and {}",
                    id.to_text(),
                    entry.relative,
                    relative
                ));
            }
            return;
        }
        self.entries.push(IndexEntry { id, relative });
    }

    /// The relative path of an identity, empty when unknown.
    pub fn path_for(&self, id: Guid) -> &str {
        self.entries
            .iter()
            .find(|entry| entry.id == id)
            .map_or("", |entry| entry.relative.as_str())
    }

    /// The identity of a relative path, unset when unknown.
    pub fn id_for(&self, relative: &str) -> Guid {
        self.entries
            .iter()
            .find(|entry| entry.relative == relative)
            .map_or(Guid::NONE, |entry| entry.id)
    }

    /// Every entry.
    pub fn entries(&self) -> &[IndexEntry] {
        &self.entries
    }

    /// The messages of identities found at more than one path.
    pub fn duplicates(&self) -> &[String] {
        &self.duplicates
    }
}
