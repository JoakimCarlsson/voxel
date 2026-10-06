//! Per-thread zone streams for the threads that are not the frame thread.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::model::Zone;
use crate::names;

/// The name id a thread has not chosen.
const UNNAMED: u32 = u32::MAX;

/// The calling thread's cached stream and its remembered name.
struct Local {
    /// The generation of the stream set the cached stream belongs to.
    generation: u64,
    /// The cached stream.
    stream: Option<Arc<Stream>>,
    /// The name the thread asked for, or [`UNNAMED`].
    name: u32,
}

thread_local! {
    /// The calling thread's cache.
    static LOCAL: RefCell<Local> = const {
        RefCell::new(Local { generation: 0, stream: None, name: UNNAMED })
    };
}

/// The next generation to hand to a stream set.
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Records the profile name the calling thread uses for its stream.
pub fn remember_thread_name(name: u32) {
    LOCAL.with(|local| local.borrow_mut().name = name);
}

/// A finished zone awaiting collection.
struct Completed {
    /// Interned name id.
    name: u32,
    /// Nesting depth, 0 for a root.
    depth: u32,
    /// Start in milliseconds since the origin.
    begin_ms: f64,
    /// Length in milliseconds.
    duration_ms: f64,
}

/// What one thread has recorded.
struct StreamState {
    /// The stream's name id.
    name: u32,
    /// Finished zones.
    done: Vec<Completed>,
    /// Zones begun and not ended: name and start.
    open: Vec<(u32, f64)>,
}

/// The zones recorded by one thread.
struct Stream {
    /// The recorded state.
    state: Mutex<StreamState>,
}

/// Per-thread zone streams.
pub struct WorkerStreams {
    /// Time origin that zone times are measured from.
    start: Instant,
    /// Identifies this set in the thread caches.
    generation: u64,
    /// Every stream created.
    streams: Mutex<Vec<Arc<Stream>>>,
}

impl WorkerStreams {
    /// Creates an empty set of streams measured from `start`.
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            streams: Mutex::new(Vec::new()),
        }
    }

    /// Milliseconds since the origin.
    fn elapsed_ms(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }

    /// Finds or creates the calling thread's stream.
    fn current(&self) -> Arc<Stream> {
        LOCAL.with(|local| {
            let mut local = local.borrow_mut();
            if local.generation == self.generation
                && let Some(stream) = &local.stream
            {
                return Arc::clone(stream);
            }
            let name = if local.name == UNNAMED {
                names::intern("worker")
            } else {
                local.name
            };
            let stream = Arc::new(Stream {
                state: Mutex::new(StreamState {
                    name,
                    done: Vec::new(),
                    open: Vec::new(),
                }),
            });
            self.streams
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Arc::clone(&stream));
            local.generation = self.generation;
            local.stream = Some(Arc::clone(&stream));
            stream
        })
    }

    /// Opens a zone on the calling thread's stream.
    pub fn begin(&self, name: u32) {
        let stream = self.current();
        let now = self.elapsed_ms();
        stream
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .open
            .push((name, now));
    }

    /// Closes the innermost open zone on the calling thread's stream; does
    /// nothing when the thread has no stream or no open zone.
    pub fn end(&self) {
        let cached = LOCAL.with(|local| {
            let local = local.borrow();
            if local.generation == self.generation {
                local.stream.clone()
            } else {
                None
            }
        });
        let Some(stream) = cached else {
            return;
        };
        let now = self.elapsed_ms();
        let mut state = stream.state.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((name, begin)) = state.open.pop() else {
            return;
        };
        let depth = u32::try_from(state.open.len()).unwrap_or(u32::MAX);
        state.done.push(Completed {
            name,
            depth,
            begin_ms: begin,
            duration_ms: now - begin,
        });
    }

    /// Names the calling thread's stream, creating it on first use.
    pub fn name_current_thread(&self, name: u32) {
        let stream = self.current();
        stream
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .name = name;
    }

    /// Drains completed zones from every stream: one root zone per busy stream
    /// followed by its zones in begin order.
    pub fn collect(&self, frame_begin_ms: f64) -> Vec<Zone> {
        let mut zones = Vec::new();
        let streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        for stream in streams.iter() {
            append_stream(&mut zones, stream, frame_begin_ms);
        }
        zones
    }
}

/// Moves one stream's completed zones into a flat zone list.
fn append_stream(zones: &mut Vec<Zone>, stream: &Stream, frame_begin_ms: f64) {
    let (mut done, name) = {
        let mut state = stream.state.lock().unwrap_or_else(PoisonError::into_inner);
        (std::mem::take(&mut state.done), state.name)
    };
    if done.is_empty() {
        return;
    }
    done.sort_by(|a, b| {
        a.begin_ms
            .partial_cmp(&b.begin_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.depth.cmp(&b.depth))
    });
    let first = done.first().map_or(0.0, |zone| zone.begin_ms);
    let busy_ms: f64 = done
        .iter()
        .filter(|zone| zone.depth == 0)
        .map(|zone| zone.duration_ms)
        .sum();
    let root = i32::try_from(zones.len()).unwrap_or(i32::MAX);
    zones.push(Zone {
        name,
        parent: -1,
        begin_ms: first - frame_begin_ms,
        duration_ms: busy_ms,
    });
    let mut stack: Vec<(i64, i32)> = vec![(-1, root)];
    for zone in &done {
        let depth = i64::from(zone.depth);
        while stack.len() > 1 && stack.last().is_some_and(|top| top.0 >= depth) {
            stack.pop();
        }
        let index = i32::try_from(zones.len()).unwrap_or(i32::MAX);
        let parent = stack.last().map_or(-1, |top| top.1);
        zones.push(Zone {
            name: zone.name,
            parent,
            begin_ms: zone.begin_ms - frame_begin_ms,
            duration_ms: zone.duration_ms,
        });
        stack.push((depth, index));
    }
}
