//! The profiling calls: interned names, the frame recorder, the zone scopes
//! bound to the calling thread, and capture reading, statistics and trace
//! export.
//!
//! A recorder and a capture reader are named by tokens. Variable-sized results
//! come back through caller-sized buffers: the call fills what fits and sets
//! the buffer's length to the full size.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::slice;
use std::sync::{Mutex, PoisonError};

use voxel_diagnostic::capture::{self, Reader, summarize};
use voxel_diagnostic::{Counter, FrameProfiler, Zone, active, names};

use super::buffer::Buffer;
use super::profile_wire::{decode_capture, encode_events, encode_summary};
use super::registry::Registry;

/// A capture reader and the encoded changes the caller has not fully taken.
struct ReaderEntry {
    /// The parser.
    reader: Mutex<Reader>,
    /// Encoded changes waiting for a buffer large enough.
    encoded: Mutex<Vec<u8>>,
}

/// Every recorder.
static RECORDERS: Registry<FrameProfiler> = Registry::new();

/// Every capture reader.
static READERS: Registry<ReaderEntry> = Registry::new();

/// The `n` values behind a pointer; empty for null or zero.
///
/// # Safety
///
/// `data` must be readable for `count` values when it is not null.
unsafe fn values<'a, T>(data: *const T, count: usize) -> &'a [T] {
    if data.is_null() || count == 0 {
        &[]
    } else {
        // SAFETY: the caller guarantees `data` is readable for `count` values.
        unsafe { slice::from_raw_parts(data, count) }
    }
}

/// The text behind a pointer, repaired where it is not UTF-8.
///
/// # Safety
///
/// `data` must be readable for `length` bytes when it is not null.
unsafe fn text(data: *const u8, length: usize) -> String {
    // SAFETY: the caller guarantees `data` is readable for `length` bytes.
    String::from_utf8_lossy(unsafe { values(data, length) }).into_owned()
}

/// Runs `action` on the recorder a token names.
fn with_recorder(token: u64, action: impl FnOnce(&FrameProfiler)) {
    if let Some(recorder) = RECORDERS.get(token) {
        let _ = catch_unwind(AssertUnwindSafe(|| action(&recorder)));
    }
}

/// Maps a name to a stable id, registering it on first sight.
///
/// # Safety
///
/// `data` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_profile_intern(data: *const u8, length: usize) -> u32 {
    // SAFETY: the caller guarantees `data` is readable for `length` bytes.
    names::intern(&unsafe { text(data, length) })
}

/// Creates a capture file and returns its recorder's token, or zero with
/// `message` filled.
///
/// # Safety
///
/// `path` must be readable for `length` bytes and `message` a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_profiler_create(
    path: *const u8,
    length: usize,
    message: *mut Buffer,
) -> u64 {
    // SAFETY: the caller guarantees `path` is readable for `length` bytes.
    let target = PathBuf::from(unsafe { text(path, length) });
    match FrameProfiler::create(&target) {
        Ok(recorder) => RECORDERS.insert(recorder),
        Err(error) => {
            // SAFETY: the caller guarantees `message` is a valid buffer.
            unsafe { (*message).fill(error.as_bytes()) };
            0
        }
    }
}

/// Flushes and closes a recorder, unbinds it and drops it.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profiler_destroy(profiler: u64) {
    if let Some(recorder) = RECORDERS.get(profiler) {
        recorder.finish();
        active::release(&recorder);
    }
    RECORDERS.remove(profiler);
}

/// Binds a recorder to the calling thread and shares it with the workers; zero
/// unbinds.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profiler_bind(profiler: u64) {
    active::set_active(RECORDERS.get(profiler));
}

/// Opens the startup frame.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profiler_begin_startup(profiler: u64) {
    with_recorder(profiler, FrameProfiler::begin_startup);
}

/// Opens a frame.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profiler_begin_frame(profiler: u64, index: u64, warmup: u32) {
    with_recorder(profiler, |recorder| {
        recorder.begin_frame(index, warmup != 0);
    });
}

/// Closes the open frame.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profiler_end_frame(profiler: u64) {
    with_recorder(profiler, FrameProfiler::end_frame);
}

/// Flushes any frame waiting for GPU data and closes the file.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profiler_finish(profiler: u64) {
    if let Some(recorder) = RECORDERS.get(profiler) {
        recorder.finish();
        active::release(&recorder);
    }
}

/// A zone as C++ lays it out: `u32 name, i32 parent, f64 begin, f64 duration`.
#[repr(C)]
pub struct ZoneC {
    /// Interned name id.
    name: u32,
    /// Parent zone index, or -1.
    parent: i32,
    /// Start in milliseconds.
    begin_ms: f64,
    /// Length in milliseconds.
    duration_ms: f64,
}

/// A counter as C++ lays it out: `u32 name`, padding, `f64 value`.
#[repr(C)]
pub struct CounterC {
    /// Interned name id.
    name: u32,
    /// Alignment of the value.
    padding: u32,
    /// The value.
    value: f64,
}

const _: () = assert!(size_of::<ZoneC>() == 24);
const _: () = assert!(size_of::<CounterC>() == 16);

/// Attaches GPU zones and counters to the frame the calling thread's recorder
/// awaits them for and writes it.
///
/// # Safety
///
/// `zones` and `counters` must be readable for their counts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_profile_submit_gpu(
    frame: u64,
    zones: *const ZoneC,
    zone_count: usize,
    counters: *const CounterC,
    counter_count: usize,
) {
    // SAFETY: the caller guarantees both arrays are readable for their counts.
    let (zones, counters) = unsafe {
        (
            values(zones, zone_count)
                .iter()
                .map(|zone| Zone {
                    name: zone.name,
                    parent: zone.parent,
                    begin_ms: zone.begin_ms,
                    duration_ms: zone.duration_ms,
                })
                .collect::<Vec<_>>(),
            values(counters, counter_count)
                .iter()
                .map(|counter| Counter {
                    name: counter.name,
                    value: counter.value,
                })
                .collect::<Vec<_>>(),
        )
    };
    let _ = catch_unwind(AssertUnwindSafe(|| {
        active::submit_gpu(frame, zones, &counters)
    }));
}

/// Holds the open frame of the calling thread's recorder until its GPU results
/// are submitted.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_expect_gpu() {
    let _ = catch_unwind(active::expect_gpu);
}

/// The number of the calling thread's recorder's most recent frame.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_frame_index() -> u64 {
    catch_unwind(active::frame_index).unwrap_or(0)
}

/// Whether a recorder is bound to the calling thread.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_bound() -> u32 {
    u32::from(catch_unwind(active::is_bound).unwrap_or(false))
}

/// Begins a zone on the calling thread's recorder or a worker stream; returns
/// the value to end it with, or -1 when nothing recorded.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_scope_begin(name: u32) -> i32 {
    catch_unwind(|| active::begin_scope(name)).unwrap_or(-1)
}

/// Ends a zone begun by [`voxel_profile_scope_begin`].
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_scope_end(zone: i32) {
    let _ = catch_unwind(|| active::end_scope(zone));
}

/// Reopens a suspended zone on the calling thread's recorder.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_zone_resume(zone: i32) {
    let _ = catch_unwind(|| active::resume_zone(zone));
}

/// Closes a zone temporarily on the calling thread's recorder.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_zone_suspend(zone: i32, elapsed_ms: f64) {
    let _ = catch_unwind(|| active::suspend_zone(zone, elapsed_ms));
}

/// Milliseconds since the calling thread's open frame began, 0 when none is
/// open.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_now_ms() -> f64 {
    catch_unwind(active::now_ms).unwrap_or(0.0)
}

/// Whether a recorder has a frame open on the calling thread.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_recording() -> u32 {
    u32::from(catch_unwind(active::profiling).unwrap_or(false))
}

/// Records a counter in the open frame of the calling thread's recorder.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_counter(name: u32, value: f64) {
    let _ = catch_unwind(|| active::counter(name, value));
}

/// Labels the calling thread in captured worker zones.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_thread_name(name: u32) {
    let _ = catch_unwind(|| active::thread_name(name));
}

/// Creates a capture reader that keeps at most `frame_limit` frames, 0 for
/// all.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_reader_create(frame_limit: usize) -> u64 {
    READERS.insert(ReaderEntry {
        reader: Mutex::new(Reader::new(frame_limit, true)),
        encoded: Mutex::new(Vec::new()),
    })
}

/// Drops a capture reader.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_reader_destroy(reader: u64) {
    READERS.remove(reader);
}

/// Runs `action` on the reader a token names.
fn with_reader<R>(token: u64, fallback: R, action: impl FnOnce(&ReaderEntry) -> R) -> R {
    READERS.get(token).map_or(fallback, |entry| action(&entry))
}

/// Appends capture bytes and parses every complete line.
///
/// # Safety
///
/// `data` must be readable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_profile_reader_feed(reader: u64, data: *const u8, length: usize) {
    // SAFETY: the caller guarantees `data` is readable for `length` bytes.
    let bytes = unsafe { values(data, length) };
    with_reader(reader, (), |entry| {
        entry
            .reader
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .feed(bytes);
    });
}

/// Discards the capture, the pending text, the error and the untaken changes.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_reader_clear(reader: u64) {
    with_reader(reader, (), |entry| {
        entry
            .reader
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        entry
            .encoded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    });
}

/// Writes the parse error, empty when none occurred.
///
/// # Safety
///
/// `out` must be a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_profile_reader_error(reader: u64, out: *mut Buffer) {
    let error = with_reader(reader, String::new(), |entry| {
        entry
            .reader
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .error()
            .to_owned()
    });
    // SAFETY: the caller guarantees `out` is a valid buffer.
    unsafe { (*out).fill(error.as_bytes()) };
}

/// Whether a valid header line has been read.
#[unsafe(no_mangle)]
pub extern "C" fn voxel_profile_reader_has_header(reader: u64) -> u32 {
    with_reader(reader, 0, |entry| {
        u32::from(
            entry
                .reader
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .has_header(),
        )
    })
}

/// Writes the changes the reader made since they were last taken: a count,
/// then records of a `u32` kind (0 name, 1 startup, 2 frame, 3 drop front) and
/// a payload. When the buffer is too small only its length is set and the
/// changes wait for a larger one.
///
/// # Safety
///
/// `out` must be a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_profile_reader_events(reader: u64, out: *mut Buffer) {
    let encoded = with_reader(reader, Vec::new(), |entry| {
        let mut held = entry.encoded.lock().unwrap_or_else(PoisonError::into_inner);
        if held.is_empty() {
            let events = entry
                .reader
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take_events();
            if !events.is_empty() {
                *held = encode_events(&events).unwrap_or_default();
            }
        }
        held.clone()
    });
    // SAFETY: the caller guarantees `out` is a valid buffer.
    let fitted = unsafe { (*out).fill(&encoded) };
    if fitted {
        with_reader(reader, (), |entry| {
            entry
                .encoded
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        });
    }
}

/// Summarises an encoded capture, skipping warmup frames, into `out`. Returns
/// zero when the capture could not be decoded.
///
/// # Safety
///
/// `capture` must be readable for `length` bytes and `out` a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_profile_summarize(
    capture: *const u8,
    length: usize,
    first: usize,
    count: usize,
    out: *mut Buffer,
) -> u32 {
    // SAFETY: the caller guarantees `capture` is readable for `length` bytes.
    let bytes = unsafe { values(capture, length) };
    let encoded = decode_capture(bytes)
        .and_then(|decoded| encode_summary(&summarize(&decoded, first, count)));
    match encoded {
        Ok(summary) => {
            // SAFETY: the caller guarantees `out` is a valid buffer.
            unsafe { (*out).fill(&summary) };
            1
        }
        Err(_) => 0,
    }
}

/// Exports an encoded capture as Chrome trace JSON into `out`. Returns zero
/// when the capture could not be decoded.
///
/// # Safety
///
/// `capture` must be readable for `length` bytes and `out` a valid buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_profile_trace(
    capture: *const u8,
    length: usize,
    out: *mut Buffer,
) -> u32 {
    // SAFETY: the caller guarantees `capture` is readable for `length` bytes.
    let bytes = unsafe { values(capture, length) };
    match decode_capture(bytes) {
        Ok(decoded) => {
            // SAFETY: the caller guarantees `out` is a valid buffer.
            unsafe { (*out).fill(capture::trace_json(&decoded).as_bytes()) };
            1
        }
        Err(_) => 0,
    }
}
