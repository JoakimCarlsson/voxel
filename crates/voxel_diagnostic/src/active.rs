//! The profiler bound to the calling thread, shared with the worker threads,
//! and the zone scopes that record into it.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use crate::model::{Counter, Zone};
use crate::recorder::FrameProfiler;
use crate::workers;

/// The zone value of a scope that recorded on a worker stream.
pub const WORKER_ZONE: i32 = -2;

thread_local! {
    /// The profiler bound to the calling thread.
    static ACTIVE: RefCell<Option<Arc<FrameProfiler>>> = const { RefCell::new(None) };
}

/// The profiler worker threads record into.
static SHARED: RwLock<Option<Arc<FrameProfiler>>> = RwLock::new(None);

/// Whether [`SHARED`] holds a profiler, so idle threads skip its lock.
static SHARED_SET: AtomicBool = AtomicBool::new(false);

/// Binds a profiler to the calling thread and shares it with worker threads;
/// `None` unbinds.
pub fn set_active(profiler: Option<Arc<FrameProfiler>>) {
    SHARED_SET.store(profiler.is_some(), Ordering::Release);
    *SHARED.write().unwrap_or_else(PoisonError::into_inner) = profiler.clone();
    ACTIVE.with(|active| *active.borrow_mut() = profiler);
}

/// Unshares a profiler that is being finished, if it is the shared one.
pub fn release(profiler: &Arc<FrameProfiler>) {
    let mut shared = SHARED.write().unwrap_or_else(PoisonError::into_inner);
    if shared
        .as_ref()
        .is_some_and(|held| Arc::ptr_eq(held, profiler))
    {
        *shared = None;
        SHARED_SET.store(false, Ordering::Release);
    }
}

/// The shared profiler, when there is one.
fn shared() -> Option<Arc<FrameProfiler>> {
    if !SHARED_SET.load(Ordering::Acquire) {
        return None;
    }
    SHARED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Runs `action` on the calling thread's profiler.
fn with_active<R>(action: impl FnOnce(&FrameProfiler) -> R) -> Option<R> {
    ACTIVE.with(|active| active.borrow().as_deref().map(action))
}

/// Runs `action` on the calling thread's profiler only while it has a frame
/// open.
fn with_recording<R>(action: impl FnOnce(&FrameProfiler) -> R) -> Option<R> {
    with_active(|profiler| profiler.in_frame().then(|| action(profiler))).flatten()
}

/// Whether a profiler is recording on the calling thread.
pub fn profiling() -> bool {
    with_recording(|_| ()).is_some()
}

/// Begins a zone on the frame thread's profiler or a worker stream; returns
/// the value [`end_scope`] takes, or -1 when nothing recorded.
pub fn begin_scope(name: u32) -> i32 {
    if let Some(zone) = with_active(|profiler| profiler.begin_zone(name)) {
        return zone;
    }
    match shared() {
        Some(profiler) if profiler.begin_worker_zone(name) => WORKER_ZONE,
        _ => -1,
    }
}

/// Ends the zone a [`begin_scope`] began.
pub fn end_scope(zone: i32) {
    if zone == WORKER_ZONE {
        if let Some(profiler) = shared() {
            profiler.end_worker_zone();
        }
    } else if zone >= 0 {
        with_active(|profiler| profiler.end_zone(zone));
    }
}

/// Records a counter in the open frame of the calling thread's profiler.
pub fn counter(name: u32, value: f64) {
    with_recording(|profiler| profiler.counter(name, value));
}

/// Reopens a suspended zone on the calling thread's profiler.
pub fn resume_zone(zone: i32) {
    with_recording(|profiler| profiler.resume_zone(zone));
}

/// Closes a zone temporarily on the calling thread's profiler.
pub fn suspend_zone(zone: i32, elapsed_ms: f64) {
    with_recording(|profiler| profiler.suspend_zone(zone, elapsed_ms));
}

/// Milliseconds since the open frame began, 0 when none is open.
pub fn now_ms() -> f64 {
    with_recording(FrameProfiler::now_ms).unwrap_or(0.0)
}

/// Labels the calling thread in captured worker zones.
pub fn thread_name(name: u32) {
    workers::remember_thread_name(name);
    if !is_bound()
        && let Some(profiler) = shared()
    {
        profiler.name_worker_thread(name);
    }
}

/// Whether a profiler is bound to the calling thread, in a frame or not.
pub fn is_bound() -> bool {
    with_active(|_| ()).is_some()
}

/// The number of the calling thread's profiler's most recent frame, 0 when
/// none is bound.
pub fn frame_index() -> u64 {
    with_active(FrameProfiler::frame_index).unwrap_or(0)
}

/// Holds the calling thread's profiler's open frame for GPU results.
pub fn expect_gpu() {
    with_active(FrameProfiler::expect_gpu);
}

/// Delivers GPU results to the calling thread's profiler.
pub fn submit_gpu(frame: u64, zones: Vec<Zone>, counters: &[Counter]) {
    with_active(|profiler| profiler.submit_gpu(frame, zones, counters));
}
