//! Merging watch events: bursts, created-then-modified, created-then-removed,
//! overflow and partial release.

use voxel_platform::watch::{Change, ChangeKind};
use voxel_project::{Coalescer, QUIET_WINDOW_MS, TreeChangeKind};

/// A raw change of a path.
fn raw(relative: &str, kind: ChangeKind) -> Change {
    Change {
        relative: relative.to_owned(),
        kind,
    }
}

/// The time of the first event.
const BASE: u64 = 3_600_000;

#[test]
fn burst_becomes_one_change_after_the_quiet_window() {
    let mut burst = Coalescer::default();
    assert!(burst.is_empty());
    for _ in 0..3 {
        burst.push(&raw("a.vox", ChangeKind::Modified), BASE);
    }
    assert!(!burst.is_empty());
    assert!(burst.take_ready(BASE).is_empty());
    let once = burst.take_ready(BASE + QUIET_WINDOW_MS);
    assert_eq!(once.len(), 1);
    assert_eq!(once[0].relative, "a.vox");
    assert_eq!(once[0].kind, TreeChangeKind::Modified);
    assert!(burst.is_empty());
}

#[test]
fn created_stays_created_when_modified() {
    let mut written = Coalescer::default();
    written.push(&raw("b.vox", ChangeKind::Created), BASE);
    written.push(&raw("b.vox", ChangeKind::Modified), BASE);
    let created = written.take_ready(BASE + QUIET_WINDOW_MS);
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].kind, TreeChangeKind::Created);
}

#[test]
fn created_then_removed_cancels() {
    let mut temporary = Coalescer::default();
    temporary.push(&raw("c.tmp", ChangeKind::Created), BASE);
    temporary.push(&raw("c.tmp", ChangeKind::Removed), BASE);
    assert!(temporary.is_empty());
    assert!(temporary.take_ready(BASE + QUIET_WINDOW_MS).is_empty());
}

#[test]
fn overflow_forces_one_rescan() {
    let mut lost = Coalescer::default();
    lost.push(&raw("d.vox", ChangeKind::Modified), BASE);
    lost.push(&raw("", ChangeKind::Overflow), BASE);
    let rescan = lost.take_ready(BASE);
    assert_eq!(rescan.len(), 1);
    assert_eq!(rescan[0].kind, TreeChangeKind::Rescanned);
    assert!(lost.is_empty());
    assert!(lost.take_ready(BASE + QUIET_WINDOW_MS).is_empty());
}

#[test]
fn only_settled_changes_are_released() {
    let mut partial = Coalescer::default();
    partial.push(&raw("e.vox", ChangeKind::Modified), BASE);
    partial.push(&raw("f.vox", ChangeKind::Modified), BASE + QUIET_WINDOW_MS);
    let first = partial.take_ready(BASE + QUIET_WINDOW_MS);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].relative, "e.vox");
    assert!(!partial.is_empty());
}
