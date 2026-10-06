//! The frame recorder: CPU zones and counters of the frame thread, worker
//! zones, and GPU results delivered later, written to a capture file.

use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::format::{append_fixed, append_integer, quoted_json};
use crate::model::{Counter, Frame, Zone};
use crate::names;
use crate::workers::WorkerStreams;

/// The capture file format version this build reads and writes.
pub const CAPTURE_VERSION: u32 = 1;

/// The `format` member of a capture header.
pub const CAPTURE_FORMAT: &str = "voxel-profile";

/// Most CPU zones one frame records.
const MAX_ZONES_PER_FRAME: usize = 8192;

/// Digits after the point of every millisecond value in the file.
const NUMBER_PRECISION: usize = 4;

/// The state only the frame thread touches.
struct Recorder {
    /// The capture file, until it is finished.
    file: Option<File>,
    /// When the capture began.
    start: Instant,
    /// When the open frame began.
    frame_start: Instant,
    /// The frame being recorded.
    frame: Frame,
    /// A closed frame held until its GPU results arrive.
    awaiting_gpu: Option<Frame>,
    /// Indices of the open zones, innermost last.
    stack: Vec<i32>,
    /// The record being assembled.
    line: String,
    /// How many names the file already holds.
    names_written: usize,
    /// Whether a frame is open.
    in_frame: bool,
    /// Whether the open frame is the startup frame.
    startup: bool,
    /// Whether the open frame waits for GPU results.
    expects_gpu: bool,
}

/// Records CPU and GPU zones and counters per frame into a capture file.
pub struct FrameProfiler {
    /// Frame thread state.
    recorder: Mutex<Recorder>,
    /// Zones of the other threads.
    workers: WorkerStreams,
    /// Whether the capture file is still open.
    open: AtomicBool,
}

/// Milliseconds between two instants.
fn millis_between(from: Instant, to: Instant) -> f64 {
    to.saturating_duration_since(from).as_secs_f64() * 1000.0
}

/// Appends zones as a JSON array of `[name, parent, begin, duration]`.
fn append_zones(out: &mut String, zones: &[Zone]) {
    out.push('[');
    for (index, zone) in zones.iter().enumerate() {
        if index != 0 {
            out.push(',');
        }
        out.push('[');
        append_integer(out, i64::from(zone.name));
        out.push(',');
        append_integer(out, i64::from(zone.parent));
        out.push(',');
        append_fixed(out, zone.begin_ms, NUMBER_PRECISION);
        out.push(',');
        append_fixed(out, zone.duration_ms, NUMBER_PRECISION);
        out.push(']');
    }
    out.push(']');
}

/// Appends counters as a JSON array of `[name, value]`.
fn append_counters(out: &mut String, counters: &[Counter]) {
    out.push('[');
    for (index, counter) in counters.iter().enumerate() {
        if index != 0 {
            out.push(',');
        }
        out.push('[');
        append_integer(out, i64::from(counter.name));
        out.push(',');
        append_fixed(out, counter.value, NUMBER_PRECISION);
        out.push(']');
    }
    out.push(']');
}

impl Recorder {
    /// Milliseconds since the open frame began.
    fn now_ms(&self) -> f64 {
        millis_between(self.frame_start, Instant::now())
    }

    /// Resets the frame state and starts timing.
    fn open_frame(&mut self, index: u64) {
        self.frame_start = Instant::now();
        self.frame.index = index;
        self.frame.begin_ms = millis_between(self.start, self.frame_start);
        self.frame.duration_ms = 0.0;
        self.frame.cpu.clear();
        self.frame.gpu.clear();
        self.frame.counters.clear();
        self.frame.workers.clear();
        self.frame.warmup = false;
        self.stack.clear();
        self.expects_gpu = false;
        self.startup = false;
        self.in_frame = self.file.is_some();
    }

    /// Appends records for names interned since the last write.
    fn write_new_names(&mut self) {
        for name in names::names_from(self.names_written) {
            self.line.push_str("{\"name\":");
            append_integer(
                &mut self.line,
                i64::try_from(self.names_written).unwrap_or(0),
            );
            self.line.push_str(",\"text\":");
            self.line.push_str(&quoted_json(&name));
            self.line.push_str("}\n");
            self.names_written += 1;
        }
    }

    /// Appends one frame record, preceded by any new names, to the file.
    fn write(&mut self, frame: &Frame, kind: &str) {
        if self.file.is_none() {
            return;
        }
        self.line.clear();
        self.write_new_names();
        self.line.push_str("{\"");
        self.line.push_str(kind);
        self.line.push_str("\":");
        append_integer(&mut self.line, i64::try_from(frame.index).unwrap_or(0));
        if frame.warmup {
            self.line.push_str(",\"warmup\":true");
        }
        self.line.push_str(",\"begin\":");
        append_fixed(&mut self.line, frame.begin_ms, NUMBER_PRECISION);
        self.line.push_str(",\"ms\":");
        append_fixed(&mut self.line, frame.duration_ms, NUMBER_PRECISION);
        self.line.push_str(",\"cpu\":");
        append_zones(&mut self.line, &frame.cpu);
        self.line.push_str(",\"gpu\":");
        append_zones(&mut self.line, &frame.gpu);
        self.line.push_str(",\"workers\":");
        append_zones(&mut self.line, &frame.workers);
        self.line.push_str(",\"counters\":");
        append_counters(&mut self.line, &frame.counters);
        self.line.push_str("}\n");
        if let Some(file) = &mut self.file {
            let _ = file.write_all(self.line.as_bytes());
            let _ = file.flush();
        }
    }
}

impl FrameProfiler {
    /// Creates the capture file and writes its header; parent directories are
    /// created.
    pub fn create(output: &Path) -> Result<Self, String> {
        if let Some(parent) = output.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }
        let mut file = File::create(output)
            .map_err(|_| format!("Could not open the profile capture {}", output.display()))?;
        let header = format!("{{\"format\":\"{CAPTURE_FORMAT}\",\"version\":{CAPTURE_VERSION}}}\n");
        let _ = file.write_all(header.as_bytes());
        let _ = file.flush();
        let start = Instant::now();
        Ok(Self {
            recorder: Mutex::new(Recorder {
                file: Some(file),
                start,
                frame_start: start,
                frame: Frame {
                    cpu: Vec::with_capacity(256),
                    ..Frame::default()
                },
                awaiting_gpu: None,
                stack: Vec::with_capacity(64),
                line: String::new(),
                names_written: 0,
                in_frame: false,
                startup: false,
                expects_gpu: false,
            }),
            workers: WorkerStreams::new(start),
            open: AtomicBool::new(true),
        })
    }

    /// Locks the frame thread state.
    fn state(&self) -> MutexGuard<'_, Recorder> {
        self.recorder.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens the startup frame, written as its own record kind.
    pub fn begin_startup(&self) {
        let mut state = self.state();
        state.open_frame(0);
        state.startup = state.in_frame;
    }

    /// Opens a frame.
    pub fn begin_frame(&self, index: u64, warmup: bool) {
        let mut state = self.state();
        state.open_frame(index);
        state.frame.warmup = warmup;
    }

    /// Closes the open frame and writes it, or holds it for GPU results.
    pub fn end_frame(&self) {
        let mut state = self.state();
        if !state.in_frame {
            return;
        }
        state.in_frame = false;
        state.frame.duration_ms = state.now_ms();
        let begin = state.frame.begin_ms;
        state.frame.workers = self.workers.collect(begin);
        if state.startup {
            state.startup = false;
            let frame = state.frame.clone();
            state.write(&frame, "startup");
            return;
        }
        if let Some(waiting) = state.awaiting_gpu.take() {
            state.write(&waiting, "frame");
        }
        if state.expects_gpu {
            state.awaiting_gpu = Some(state.frame.clone());
        } else {
            let frame = state.frame.clone();
            state.write(&frame, "frame");
        }
    }

    /// Flushes any frame waiting for GPU data and closes the file; idempotent.
    pub fn finish(&self) {
        let mut state = self.state();
        if state.file.is_none() {
            return;
        }
        state.in_frame = false;
        self.open.store(false, Ordering::Release);
        if let Some(waiting) = state.awaiting_gpu.take() {
            state.write(&waiting, "frame");
        }
        state.file = None;
    }

    /// Whether a frame is open.
    pub fn in_frame(&self) -> bool {
        self.state().in_frame
    }

    /// The number of the most recently opened frame.
    pub fn frame_index(&self) -> u64 {
        self.state().frame.index
    }

    /// Milliseconds since the current frame began.
    pub fn now_ms(&self) -> f64 {
        self.state().now_ms()
    }

    /// Opens a CPU zone nested in the innermost open one; -1 when no frame is
    /// open or the zone limit is reached.
    pub fn begin_zone(&self, name: u32) -> i32 {
        let mut state = self.state();
        if !state.in_frame || state.frame.cpu.len() >= MAX_ZONES_PER_FRAME {
            return -1;
        }
        let zone = i32::try_from(state.frame.cpu.len()).unwrap_or(i32::MAX);
        let parent = state.stack.last().copied().unwrap_or(-1);
        let begin_ms = state.now_ms();
        state.frame.cpu.push(Zone {
            name,
            parent,
            begin_ms,
            duration_ms: 0.0,
        });
        state.stack.push(zone);
        zone
    }

    /// Closes a CPU zone if it is the innermost open one.
    pub fn end_zone(&self, zone: i32) {
        let mut state = self.state();
        if !state.in_frame || state.stack.last() != Some(&zone) {
            return;
        }
        let now = state.now_ms();
        if let Some(entry) = usize::try_from(zone)
            .ok()
            .and_then(|index| state.frame.cpu.get_mut(index))
        {
            entry.duration_ms = now - entry.begin_ms;
        }
        state.stack.pop();
    }

    /// Reopens a previously suspended zone as the innermost one.
    pub fn resume_zone(&self, zone: i32) {
        let mut state = self.state();
        let known = usize::try_from(zone).is_ok_and(|index| index < state.frame.cpu.len());
        if state.in_frame && known {
            state.stack.push(zone);
        }
    }

    /// Closes a zone temporarily, adding to its duration.
    pub fn suspend_zone(&self, zone: i32, elapsed_ms: f64) {
        let mut state = self.state();
        if !state.in_frame || state.stack.last() != Some(&zone) {
            return;
        }
        if let Some(entry) = usize::try_from(zone)
            .ok()
            .and_then(|index| state.frame.cpu.get_mut(index))
        {
            entry.duration_ms += elapsed_ms;
        }
        state.stack.pop();
    }

    /// Records a counter value in the open frame.
    pub fn counter(&self, name: u32, value: f64) {
        let mut state = self.state();
        if state.in_frame {
            state.frame.counters.push(Counter { name, value });
        }
    }

    /// Opens a zone on the calling non-frame thread; false when the capture is
    /// closed.
    pub fn begin_worker_zone(&self, name: u32) -> bool {
        if !self.open.load(Ordering::Acquire) {
            return false;
        }
        self.workers.begin(name);
        true
    }

    /// Closes the calling thread's innermost worker zone.
    pub fn end_worker_zone(&self) {
        self.workers.end();
    }

    /// Names the calling non-frame thread's stream.
    pub fn name_worker_thread(&self, name: u32) {
        self.workers.name_current_thread(name);
    }

    /// Holds the open frame until [`Self::submit_gpu`] delivers its GPU
    /// results.
    pub fn expect_gpu(&self) {
        let mut state = self.state();
        state.expects_gpu = state.in_frame;
    }

    /// Attaches GPU zones and counters to the frame awaiting them and writes
    /// it; ignored if `frame` is not the awaiting one.
    pub fn submit_gpu(&self, frame: u64, zones: Vec<Zone>, counters: &[Counter]) {
        let mut state = self.state();
        let Some(mut waiting) = state.awaiting_gpu.take() else {
            return;
        };
        if waiting.index != frame {
            state.awaiting_gpu = Some(waiting);
            return;
        }
        waiting.gpu = zones;
        waiting.counters.extend_from_slice(counters);
        state.write(&waiting, "frame");
    }
}
