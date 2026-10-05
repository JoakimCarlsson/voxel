//! The operating system calls: process memory and recursive directory
//! watching.
//!
//! A watch is named by a token. Its changes are drained into a caller-owned
//! buffer as records of a `u32` kind (0 created, 1 modified, 2 removed, 3
//! overflow), a `u32` path length and the path bytes, both integers in native
//! byte order.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and callbacks"
)]

use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::PathBuf;
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_platform::watch::{Change, ChangeKind, Watch};

use super::buffer::Buffer;
use super::registry::Registry;

/// Tells whether a relative path is of interest; called on the watcher's
/// thread.
type FilterFn = unsafe extern "C" fn(user: *mut c_void, path: *const u8, length: usize) -> u32;

/// The caller's filter and its user pointer.
struct Filter {
    /// The function to call.
    accepts: FilterFn,
    /// The value it is called with.
    user: *mut c_void,
}

// SAFETY: the caller promises the filter and its user value may be used from the
// watcher's thread until the watch is closed, and closing stops that thread.
unsafe impl Send for Filter {}

// SAFETY: the filter is a pure predicate over its arguments, as the caller promises.
unsafe impl Sync for Filter {}

/// A running watch and the changes drained from it but not yet delivered.
struct Entry {
    /// The watcher.
    watch: Watch,
    /// Changes that did not fit the caller's buffer.
    carried: Mutex<VecDeque<Change>>,
}

/// The running watches.
static WATCHES: Registry<Entry> = Registry::new();

/// The bytes of the current process held in physical memory, or zero where the
/// platform cannot report it.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_platform_resident_bytes() -> u64 {
    voxel_platform::memory::resident_bytes()
}

/// Starts watching a directory tree. Returns the watch token, or zero with
/// `message` filled.
///
/// # Safety
///
/// `path` must be readable for `length` bytes and `message` a valid buffer.
/// `accepts` and `user` must stay usable from another thread until
/// [`voxel_dir_watch_close`] returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_dir_watch_start(
    path: *const u8,
    length: usize,
    accepts: FilterFn,
    user: *mut c_void,
    message: *mut Buffer,
) -> u64 {
    let bytes = if path.is_null() || length == 0 {
        &[]
    } else {
        // SAFETY: the caller guarantees `path` is readable for `length` bytes.
        unsafe { slice::from_raw_parts(path, length) }
    };
    let root = PathBuf::from(String::from_utf8_lossy(bytes).into_owned());
    let filter = Filter { accepts, user };
    let started = Watch::start(&root, move |relative: &str| {
        let filter = &filter;
        // SAFETY: the caller guarantees the filter may run on the watcher's thread
        // and `relative` is readable for its length.
        unsafe { (filter.accepts)(filter.user, relative.as_ptr(), relative.len()) != 0 }
    });
    match started {
        Ok(watch) => WATCHES.insert(Entry {
            watch,
            carried: Mutex::new(VecDeque::new()),
        }),
        Err(error) => {
            // SAFETY: the caller guarantees `message` is a valid buffer.
            unsafe { (*message).fill(error.to_string().as_bytes()) };
            0
        }
    }
}

/// Reports whether a watch is running and delivering changes.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_dir_watch_active(watch: u64) -> u32 {
    WATCHES
        .get(watch)
        .map_or(0, |entry| u32::from(entry.watch.active()))
}

/// The code of a change kind.
fn kind_code(kind: ChangeKind) -> u32 {
    match kind {
        ChangeKind::Created => 0,
        ChangeKind::Modified => 1,
        ChangeKind::Removed => 2,
        ChangeKind::Overflow => 3,
    }
}

/// Appends the record of a change.
fn encode(change: &Change, out: &mut Vec<u8>) {
    let length = u32::try_from(change.relative.len()).unwrap_or(0);
    out.extend_from_slice(&kind_code(change.kind).to_ne_bytes());
    out.extend_from_slice(&length.to_ne_bytes());
    out.extend_from_slice(&change.relative.as_bytes()[..length as usize]);
}

/// Moves queued changes into `records` as far as its capacity allows, oldest
/// first, and sets its length to the bytes written. Changes that do not fit
/// wait for the next call, so a caller drains until the length is zero. A
/// change that alone exceeds the capacity is dropped.
///
/// # Safety
///
/// `records` must be a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_dir_watch_drain(watch: u64, records: *mut Buffer) {
    // SAFETY: the caller guarantees `records` is valid.
    let capacity = unsafe { (*records).capacity };
    let mut written = Vec::new();
    if let Some(entry) = WATCHES.get(watch) {
        let mut carried = entry.carried.lock().unwrap_or_else(PoisonError::into_inner);
        let mut fresh = Vec::new();
        entry.watch.drain(&mut fresh);
        carried.extend(fresh);
        while let Some(change) = carried.front() {
            let mut record = Vec::new();
            encode(change, &mut record);
            if record.len() > capacity {
                carried.pop_front();
                continue;
            }
            if written.len() + record.len() > capacity {
                break;
            }
            written.append(&mut record);
            carried.pop_front();
        }
    }
    // SAFETY: the caller guarantees `records` is valid.
    unsafe { (*records).fill(&written) };
}

/// Stops a watch. When this returns the filter is no longer running.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_dir_watch_close(watch: u64) {
    WATCHES.remove(watch);
}
