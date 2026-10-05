//! Merging bursts of raw directory events into one change per path.

use voxel_platform::watch::{Change, ChangeKind};

use crate::kind::EntryKind;

/// Milliseconds a path must stay unchanged before its change is reported.
pub const QUIET_WINDOW_MS: u64 = 150;

/// How a project entry changed on disk, numbered as the C++ `TreeChangeKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum TreeChangeKind {
    /// The entry appeared.
    Created = 0,
    /// The entry's content changed.
    Modified = 1,
    /// The entry disappeared.
    Removed = 2,
    /// Events were lost and the listing was rebuilt.
    Rescanned = 3,
}

/// A coalesced change to one project entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeChange {
    /// What happened.
    pub kind: TreeChangeKind,
    /// The path relative to the project root; empty for a rescan.
    pub relative: String,
    /// The classification of the entry once the change is applied.
    pub entry_kind: EntryKind,
}

impl TreeChange {
    /// The change that reports a rebuilt listing.
    pub const fn rescanned() -> Self {
        Self {
            kind: TreeChangeKind::Rescanned,
            relative: String::new(),
            entry_kind: EntryKind::Other,
        }
    }
}

/// A pending change for one relative path and the time of its latest event.
#[derive(Debug)]
struct Pending {
    /// The path relative to the root.
    relative: String,
    /// The merged change.
    kind: TreeChangeKind,
    /// When the latest event arrived, in milliseconds.
    at: u64,
}

/// Merges raw events per path and releases each after a quiet window.
#[derive(Debug, Default)]
pub struct Coalescer {
    /// The changes waiting for their window to pass.
    pending: Vec<Pending>,
    /// Whether events were lost since the last release.
    overflow: bool,
}

/// The tree change a raw kind becomes; an overflow maps to a modification.
const fn translated(kind: ChangeKind) -> TreeChangeKind {
    match kind {
        ChangeKind::Created => TreeChangeKind::Created,
        ChangeKind::Removed => TreeChangeKind::Removed,
        ChangeKind::Modified | ChangeKind::Overflow => TreeChangeKind::Modified,
    }
}

impl Coalescer {
    /// Records a raw change at a time, merging it with any pending change for
    /// the same path. An overflow discards what is pending and forces a rescan.
    pub fn push(&mut self, change: &Change, at: u64) {
        if change.kind == ChangeKind::Overflow {
            self.pending.clear();
            self.overflow = true;
            return;
        }
        if self.overflow || change.relative.is_empty() {
            return;
        }
        let kind = translated(change.kind);
        let Some(index) = self
            .pending
            .iter()
            .position(|entry| entry.relative == change.relative)
        else {
            self.pending.push(Pending {
                relative: change.relative.clone(),
                kind,
                at,
            });
            return;
        };
        let Some(found) = self.pending.get_mut(index) else {
            return;
        };
        if found.kind == TreeChangeKind::Created && kind == TreeChangeKind::Removed {
            self.pending.remove(index);
            return;
        }
        if found.kind != TreeChangeKind::Created || kind != TreeChangeKind::Modified {
            found.kind = kind;
        }
        found.at = at;
    }

    /// Removes and returns the changes quiet for the whole window, or a single
    /// rescan after an overflow.
    pub fn take_ready(&mut self, now: u64) -> Vec<TreeChange> {
        if self.overflow {
            self.overflow = false;
            self.pending.clear();
            return vec![TreeChange::rescanned()];
        }
        let mut ready = Vec::new();
        let mut remaining = Vec::with_capacity(self.pending.len());
        for entry in self.pending.drain(..) {
            if entry.at.saturating_add(QUIET_WINDOW_MS) <= now {
                ready.push(TreeChange {
                    kind: entry.kind,
                    relative: entry.relative,
                    entry_kind: EntryKind::Other,
                });
            } else {
                remaining.push(entry);
            }
        }
        self.pending = remaining;
        ready
    }

    /// Tells whether no change and no overflow is pending.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && !self.overflow
    }

    /// Discards every pending change and any overflow.
    pub fn clear(&mut self) {
        self.pending.clear();
        self.overflow = false;
    }
}
