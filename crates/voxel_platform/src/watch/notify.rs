//! Directory watching through the `notify` crate.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use notify::event::{ModifyKind, RenameMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use super::{Change, ChangeKind, Error, Filter};

/// The most changes held before the queue is replaced by an overflow.
const MAX_PENDING_CHANGES: usize = 4096;

/// State shared between the backend and the watcher's callback thread.
struct Shared {
    /// The canonical watched root.
    root: PathBuf,
    /// Selects the relative paths that are queued.
    filter: Filter,
    /// Changes waiting for a drain, oldest first.
    pending: Mutex<Vec<Change>>,
    /// Set when changes were lost since the last drain.
    lost: AtomicBool,
    /// Cleared when the watch can no longer deliver changes.
    active: AtomicBool,
}

/// A `notify` watcher with its queue.
pub(super) struct Backend {
    /// The shared queue and flags.
    shared: Arc<Shared>,
    /// Keeps the watch alive; dropping it stops delivery.
    _watcher: RecommendedWatcher,
}

impl fmt::Debug for Backend {
    /// Shows whether the watch is active.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Backend")
            .field("root", &self.shared.root)
            .field("active", &self.active())
            .finish_non_exhaustive()
    }
}

impl Backend {
    /// Watches `root` recursively and queues changes the filter accepts.
    pub(super) fn start(root: &Path, filter: Filter) -> Result<Self, Error> {
        let root = root
            .canonicalize()
            .map_err(|failure| Error::Backend(failure.to_string()))?;
        let shared = Arc::new(Shared {
            root: root.clone(),
            filter,
            pending: Mutex::new(Vec::new()),
            lost: AtomicBool::new(false),
            active: AtomicBool::new(true),
        });
        let callback_state = Arc::clone(&shared);
        let mut watcher = notify::recommended_watcher(move |result| callback_state.handle(result))
            .map_err(backend_error)?;
        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(backend_error)?;
        Ok(Self {
            shared,
            _watcher: watcher,
        })
    }

    /// Reports whether the watch is still delivering changes.
    pub(super) fn active(&self) -> bool {
        self.shared.active.load(Ordering::Relaxed)
    }

    /// Moves the queued changes to `out`, or reports a single overflow after a
    /// loss.
    pub(super) fn drain(&self, out: &mut Vec<Change>) {
        let mut pending = self.shared.queue();
        if self.shared.lost.swap(false, Ordering::Relaxed) {
            pending.clear();
            out.push(Change {
                relative: String::new(),
                kind: ChangeKind::Overflow,
            });
            return;
        }
        out.append(&mut pending);
    }
}

/// Converts a `notify` failure into a watch error.
fn backend_error(failure: notify::Error) -> Error {
    Error::Backend(failure.to_string())
}

impl Shared {
    /// Locks the queue, recovering it if a callback panicked.
    fn queue(&self) -> MutexGuard<'_, Vec<Change>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Flags that changes were lost.
    fn report_loss(&self) {
        self.lost.store(true, Ordering::Relaxed);
    }

    /// Handles one delivery from the backend.
    fn handle(&self, result: notify::Result<Event>) {
        let Ok(event) = result else {
            self.report_loss();
            return;
        };
        if event.need_rescan() {
            self.report_loss();
            return;
        }
        if self.root_removed(&event) {
            self.report_loss();
            self.active.store(false, Ordering::Relaxed);
            return;
        }
        let batch = self.changes(&event);
        self.publish(batch);
    }

    /// Reports whether the event is the removal of the watched root itself.
    fn root_removed(&self, event: &Event) -> bool {
        matches!(event.kind, EventKind::Remove(_)) && event.paths.contains(&self.root)
    }

    /// Appends a batch to the queue, replacing the queue by a loss flag if it
    /// would overflow.
    fn publish(&self, mut batch: Vec<Change>) {
        let mut pending = self.queue();
        if pending.len() + batch.len() > MAX_PENDING_CHANGES {
            pending.clear();
            self.report_loss();
            return;
        }
        pending.append(&mut batch);
    }

    /// Converts an event into the changes whose paths pass the filter.
    fn changes(&self, event: &Event) -> Vec<Change> {
        kinds_of(event)
            .into_iter()
            .filter_map(|(path, kind)| {
                let relative = self.relative(path)?;
                (self.filter)(&relative).then_some(Change { relative, kind })
            })
            .collect()
    }

    /// Returns the path below the root with forward slashes, or nothing for the
    /// root itself or a path outside it.
    fn relative(&self, path: &Path) -> Option<String> {
        let below = path.strip_prefix(&self.root).ok()?;
        let text = below.to_string_lossy().replace('\\', "/");
        (!text.is_empty()).then_some(text)
    }
}

/// Pairs each path of an event with the change kind it stands for; renames
/// become a removal of the old name and a creation of the new one, from the
/// separate `From` and `To` events, so the combined event adds nothing.
fn kinds_of(event: &Event) -> Vec<(&Path, ChangeKind)> {
    let paths = event.paths.iter().map(PathBuf::as_path);
    match event.kind {
        EventKind::Access(_) => Vec::new(),
        EventKind::Create(_) => paths.map(|path| (path, ChangeKind::Created)).collect(),
        EventKind::Remove(_) => paths.map(|path| (path, ChangeKind::Removed)).collect(),
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
            paths.map(|path| (path, ChangeKind::Removed)).collect()
        }
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => {
            paths.map(|path| (path, ChangeKind::Created)).collect()
        }
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => Vec::new(),
        _ => paths.map(|path| (path, ChangeKind::Modified)).collect(),
    }
}

impl Drop for Backend {
    /// Marks the watch inactive and discards what is still queued.
    fn drop(&mut self) {
        self.shared.active.store(false, Ordering::Relaxed);
        self.shared.queue().clear();
    }
}
