//! The asset cache calls: the bookkeeping behind `AssetLibrary`.
//!
//! A cache is named by a token its `create` call returns. The caller keeps the
//! loaded values and this side says which slot holds which path. Paths are
//! passed raw and come back as the normalised key the cache uses.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::slice;
use std::sync::{Mutex, MutexGuard, PoisonError};

use voxel_document::Guid;
use voxel_project::{AssetCache, AssetKind, normalize_key, resolve_reference};

use super::buffer::Buffer;
use super::call::fail;
use super::registry::Registry;
use super::status::Status;

/// The live caches.
static CACHES: Registry<Mutex<AssetCache>> = Registry::new();

/// Locks a mutex, taking the data of a poisoned one.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The text of a pointer and a length, or the reason it is not text.
///
/// # Safety
///
/// `text` must be valid for reads of `length` bytes, or `length` must be zero,
/// in which case `text` may be null.
unsafe fn text_of<'a>(text: *const u8, length: usize) -> Result<&'a str, &'static str> {
    if length == 0 {
        return Ok("");
    }
    if text.is_null() {
        return Err("asset cache text pointer is null");
    }
    // SAFETY: the caller guarantees `text` is readable for `length` bytes.
    let bytes = unsafe { slice::from_raw_parts(text, length) };
    std::str::from_utf8(bytes).map_err(|_| "asset path is not valid UTF-8")
}

/// Normalises a path, writes the key into `key` and runs `operation` on the
/// cache with it.
///
/// # Safety
///
/// - `path` must satisfy the contract of [`text_of`].
/// - `key` and `message` must point to valid `Buffer` values whose `data` is
///   valid for writes of `capacity` bytes, or whose `capacity` is zero.
unsafe fn with_key(
    cache: u64,
    path: *const u8,
    length: usize,
    key: *mut Buffer,
    message: *mut Buffer,
    operation: impl FnOnce(&mut AssetCache, &str) -> i32,
) -> i32 {
    // SAFETY: the caller guarantees both pointers are valid and unaliased.
    let (Some(key), Some(message)) = (unsafe { key.as_mut() }, unsafe { message.as_mut() }) else {
        return Status::Internal as i32;
    };
    // SAFETY: the caller guarantees `path` is readable for `length` bytes.
    let path = match unsafe { text_of(path, length) } {
        Ok(path) => path,
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Err(text) => return unsafe { fail(message, Status::InvalidArgument, text) },
    };
    let normalized = match normalize_key(path) {
        Ok(normalized) => normalized,
        Err(error) => {
            // SAFETY: the caller guarantees `message` is writable for its capacity.
            return unsafe { fail(message, Status::InvalidArgument, &error.to_string()) };
        }
    };
    // SAFETY: the caller guarantees `key` is writable for its capacity.
    if !unsafe { key.fill(normalized.as_bytes()) } {
        return Status::BufferTooSmall as i32;
    }
    let Some(cache) = CACHES.get(cache) else {
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        return unsafe { fail(message, Status::Internal, "no such asset cache") };
    };
    operation(&mut locked(&cache), &normalized)
}

/// Creates an empty asset cache and returns its token.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_asset_cache_create() -> u64 {
    CACHES.insert(Mutex::new(AssetCache::new()))
}

/// Drops an asset cache.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_asset_cache_close(cache: u64) {
    CACHES.remove(cache);
}

/// Looks up the slot holding the asset of `kind` at a path.
///
/// Returns `Ok` and the slot in `slot` on a hit, `Missing` when the asset is not
/// cached, `BufferTooSmall` when `key` cannot hold the normalised path (its
/// length never exceeds the path's), and `InvalidArgument` with a description in
/// `message` when the path is empty or leaves the root. On every status but
/// `InvalidArgument` and `Internal`, `key` holds the normalised path.
///
/// # Safety
///
/// - `path` must be valid for reads of `length` bytes, or `length` must be zero,
///   in which case `path` may be null.
/// - `key` and `message` must point to valid `Buffer` values whose `data` is
///   valid for writes of `capacity` bytes, or whose `capacity` is zero; `slot`
///   must be valid for a write.
/// - None of the memory may be accessed by another thread during the call, and
///   the buffers must not overlap `path` or each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_asset_cache_find(
    cache: u64,
    kind: u32,
    path: *const u8,
    length: usize,
    key: *mut Buffer,
    slot: *mut u32,
    message: *mut Buffer,
) -> i32 {
    let Some(kind) = AssetKind::from_code(kind) else {
        return Status::Internal as i32;
    };
    // SAFETY: the caller's guarantees are exactly those `with_key` requires.
    unsafe {
        with_key(cache, path, length, key, message, |cache, key| {
            match (cache.find(kind, key), slot.as_mut()) {
                (Some(found), Some(slot)) => {
                    *slot = found;
                    Status::Ok as i32
                }
                (None, _) => Status::Missing as i32,
                _ => Status::Internal as i32,
            }
        })
    }
}

/// Gives the asset of `kind` at a path a slot: the one it holds, or a new one.
/// The caller stores its value there.
///
/// Returns `Ok` and the slot in `slot`; the other statuses and `key` are those
/// of [`voxel_asset_cache_find`].
///
/// # Safety
///
/// The contract of [`voxel_asset_cache_find`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_asset_cache_claim(
    cache: u64,
    kind: u32,
    path: *const u8,
    length: usize,
    key: *mut Buffer,
    slot: *mut u32,
    message: *mut Buffer,
) -> i32 {
    let Some(kind) = AssetKind::from_code(kind) else {
        return Status::Internal as i32;
    };
    // SAFETY: the caller's guarantees are exactly those `with_key` requires.
    unsafe {
        with_key(cache, path, length, key, message, |cache, key| {
            match (cache.claim(kind, key), slot.as_mut()) {
                (Some(claimed), Some(slot)) => {
                    *slot = claimed;
                    Status::Ok as i32
                }
                _ => Status::Internal as i32,
            }
        })
    }
}

/// Drops the assets of every kind at a path. A path that is empty or leaves the
/// root names nothing and is ignored.
///
/// `slots` receives one entry per kind, in code order: the slot that was freed,
/// or `UINT32_MAX` when that kind held nothing there.
///
/// # Safety
///
/// - `path` must be valid for reads of `length` bytes, or `length` must be zero,
///   in which case `path` may be null.
/// - `slots` must be valid for writes of seven `uint32_t`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_asset_cache_forget(
    cache: u64,
    path: *const u8,
    length: usize,
    slots: *mut u32,
) {
    let Some(cache) = CACHES.get(cache) else {
        return;
    };
    // SAFETY: the caller guarantees `path` is readable for `length` bytes.
    let Ok(path) = (unsafe { text_of(path, length) }) else {
        return;
    };
    let Ok(key) = normalize_key(path) else {
        return;
    };
    if slots.is_null() {
        return;
    }
    // SAFETY: the caller guarantees `slots` is writable for one entry per kind.
    let out = unsafe { slice::from_raw_parts_mut(slots, AssetKind::COUNT) };
    let freed = locked(&cache).forget(&key);
    for (entry, slot) in out.iter_mut().zip(freed) {
        *entry = slot.unwrap_or(u32::MAX);
    }
}

/// Drops every cached asset and every pending load.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_asset_cache_clear(cache: u64) {
    if let Some(cache) = CACHES.get(cache) {
        locked(&cache).clear();
    }
}

/// Marks a prefab key as loading. Returns 1 when it was not, and 0 when it
/// already was, which means the prefab instances itself.
///
/// # Safety
///
/// `key` must be valid for reads of `length` bytes, or `length` must be zero,
/// in which case `key` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_asset_cache_begin_load(
    cache: u64,
    key: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: the caller guarantees `key` is readable for `length` bytes.
    let (Some(cache), Ok(key)) = (CACHES.get(cache), unsafe { text_of(key, length) }) else {
        return 0;
    };
    i32::from(locked(&cache).begin_load(key))
}

/// Marks a prefab key as no longer loading.
///
/// # Safety
///
/// `key` must be valid for reads of `length` bytes, or `length` must be zero,
/// in which case `key` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_asset_cache_end_load(cache: u64, key: *const u8, length: usize) {
    // SAFETY: the caller guarantees `key` is readable for `length` bytes.
    if let (Some(cache), Ok(key)) = (CACHES.get(cache), unsafe { text_of(key, length) }) {
        locked(&cache).end_load(key);
    }
}

/// Resolves an asset reference to the path the index found for it.
///
/// `found` is the index's path for the identifier, empty when it has none. On
/// `Ok`, `output` holds the path; on `BufferTooSmall`, `output.length` is the
/// size needed; otherwise `message` describes why the reference cannot be
/// resolved.
///
/// # Safety
///
/// - `last_known` and `found` must be valid for reads of their lengths, or the
///   length must be zero, in which case the pointer may be null.
/// - `output` and `message` must point to valid `Buffer` values whose `data` is
///   valid for writes of `capacity` bytes, or whose `capacity` is zero.
/// - None of the memory may be accessed by another thread during the call, and
///   the buffers must not overlap the inputs or each other.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_asset_resolve(
    high: u64,
    low: u64,
    last_known: *const u8,
    last_known_length: usize,
    found: *const u8,
    found_length: usize,
    output: *mut Buffer,
    message: *mut Buffer,
) -> i32 {
    // SAFETY: the caller guarantees both pointers are valid and unaliased.
    let (Some(output), Some(message)) = (unsafe { output.as_mut() }, unsafe { message.as_mut() })
    else {
        return Status::Internal as i32;
    };
    // SAFETY: the caller guarantees both texts are readable for their lengths.
    let texts = unsafe {
        (
            text_of(last_known, last_known_length),
            text_of(found, found_length),
        )
    };
    let (Ok(last_known), Ok(found)) = texts else {
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        return unsafe { fail(message, Status::Internal, "asset reference text is invalid") };
    };
    match resolve_reference(Guid { high, low }, last_known, found) {
        Ok(path) => {
            // SAFETY: the caller guarantees `output` is writable for its capacity.
            if unsafe { output.fill(path.as_bytes()) } {
                Status::Ok as i32
            } else {
                Status::BufferTooSmall as i32
            }
        }
        // SAFETY: the caller guarantees `message` is writable for its capacity.
        Err(text) => unsafe { fail(message, Status::Runtime, &text) },
    }
}
