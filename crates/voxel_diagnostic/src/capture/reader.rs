//! Incremental parsing of newline-delimited JSON capture text.

use std::fs;
use std::path::Path;

use voxel_document::{Value, parse_json};

use crate::model::{Capture, Counter, Frame, Zone};
use crate::recorder::{CAPTURE_FORMAT, CAPTURE_VERSION};

/// One change a line made to the capture, for a consumer that mirrors it.
#[derive(Clone, Debug)]
pub enum Event {
    /// A name was registered.
    Name {
        /// Name id.
        id: u32,
        /// Name text.
        text: String,
    },
    /// The startup frame was read.
    Startup(Frame),
    /// A frame was appended.
    Frame(Frame),
    /// The oldest frame was dropped to honour the frame limit.
    DropFront,
}

/// Incrementally parses capture text.
#[derive(Default)]
pub struct Reader {
    /// What has been parsed.
    capture: Capture,
    /// Bytes after the last newline.
    pending: Vec<u8>,
    /// The first parse failure, empty when none.
    error: String,
    /// Frames retained, 0 for unlimited.
    frame_limit: usize,
    /// Whether a valid header has been read.
    header: bool,
    /// Whether changes are recorded as events.
    emit: bool,
    /// Changes not yet taken.
    events: Vec<Event>,
}

/// Reads a JSON number as an index.
fn as_index(value: &Value) -> u32 {
    value.as_number().unwrap_or(0.0) as u32
}

/// Decodes an array of `[name, parent, begin, duration]` zones; short entries
/// are skipped.
fn read_zones(array: Option<&Value>) -> Vec<Zone> {
    let Some(array) = array.filter(|value| value.is_array()) else {
        return Vec::new();
    };
    array
        .items()
        .iter()
        .filter_map(|entry| {
            let fields = entry.items();
            let [name, parent, begin, duration, ..] = fields else {
                return None;
            };
            Some(Zone {
                name: as_index(name),
                parent: parent.as_number().unwrap_or(0.0) as i32,
                begin_ms: begin.as_number().unwrap_or(0.0),
                duration_ms: duration.as_number().unwrap_or(0.0),
            })
        })
        .collect()
}

/// Decodes an array of `[name, value]` counters; short entries are skipped.
fn read_counters(array: Option<&Value>) -> Vec<Counter> {
    let Some(array) = array.filter(|value| value.is_array()) else {
        return Vec::new();
    };
    array
        .items()
        .iter()
        .filter_map(|entry| {
            let [name, value, ..] = entry.items() else {
                return None;
            };
            Some(Counter {
                name: as_index(name),
                value: value.as_number().unwrap_or(0.0),
            })
        })
        .collect()
}

/// Decodes one frame record.
fn read_frame(value: &Value, index: u64) -> Frame {
    Frame {
        index,
        warmup: value.bool_or("warmup", false),
        begin_ms: value.number_or("begin", 0.0),
        duration_ms: value.number_or("ms", 0.0),
        cpu: read_zones(value.find("cpu")),
        gpu: read_zones(value.find("gpu")),
        workers: read_zones(value.find("workers")),
        counters: read_counters(value.find("counters")),
    }
}

impl Reader {
    /// Creates a reader that keeps at most `frame_limit` frames, 0 for all, and
    /// records its changes as events when `emit` is set.
    pub fn new(frame_limit: usize, emit: bool) -> Self {
        Self {
            frame_limit,
            emit,
            ..Self::default()
        }
    }

    /// Appends bytes and parses every complete line; a failure stops parsing
    /// and is kept in [`Self::error`].
    pub fn feed(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
        let mut start = 0;
        while self.error.is_empty() {
            let Some(length) = self.pending[start..].iter().position(|&byte| byte == b'\n') else {
                break;
            };
            let line = String::from_utf8_lossy(&self.pending[start..start + length]).into_owned();
            if !line.is_empty() {
                self.read_line(&line);
            }
            start += length + 1;
        }
        self.pending.drain(..start);
    }

    /// Discards the capture, pending text and error.
    pub fn clear(&mut self) {
        self.capture = Capture::default();
        self.pending.clear();
        self.error.clear();
        self.header = false;
        self.events.clear();
    }

    /// The capture parsed so far.
    pub const fn capture(&self) -> &Capture {
        &self.capture
    }

    /// Takes the capture out of the reader.
    pub fn into_capture(self) -> Capture {
        self.capture
    }

    /// The parse error, empty when none occurred.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// Whether a valid header line has been read.
    pub const fn has_header(&self) -> bool {
        self.header
    }

    /// Takes the changes made since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Records an event when events are wanted.
    fn emit(&mut self, event: impl FnOnce() -> Event) {
        if self.emit {
            self.events.push(event());
        }
    }

    /// Parses one capture line, the header first.
    fn read_line(&mut self, line: &str) {
        let value = match parse_json(line) {
            Ok(value) => value,
            Err(problem) => {
                self.error = format!("unreadable profile line: {problem}");
                return;
            }
        };
        if !self.header {
            self.read_header(&value);
            return;
        }
        if value.find("startup").is_some() {
            let frame = read_frame(&value, 0);
            self.emit(|| Event::Startup(frame.clone()));
            self.capture.startup = Some(frame);
        } else if let Some(frame) = value.find("frame") {
            let frame = read_frame(&value, frame.as_number().unwrap_or(0.0) as u64);
            self.emit(|| Event::Frame(frame.clone()));
            self.capture.frames.push_back(frame);
            if self.frame_limit != 0 && self.capture.frames.len() > self.frame_limit {
                self.capture.frames.pop_front();
                self.emit(|| Event::DropFront);
            }
        } else if let Some(name) = value.find("name") {
            let id = as_index(name);
            let text = value.string_or("text", "").to_owned();
            let slot = id as usize;
            if self.capture.names.len() <= slot {
                self.capture.names.resize(slot + 1, String::new());
            }
            self.capture.names[slot].clone_from(&text);
            self.emit(|| Event::Name { id, text });
        }
    }

    /// Validates the header line.
    fn read_header(&mut self, value: &Value) {
        if value.string_or("format", "") != CAPTURE_FORMAT {
            self.error = "not a voxel profile capture".to_owned();
            return;
        }
        let version = value.number_or("version", 0.0) as u32;
        if version != CAPTURE_VERSION {
            self.error = format!(
                "profile capture version {version} found, version {CAPTURE_VERSION} required"
            );
            return;
        }
        self.header = true;
    }
}

/// Reads a capture file.
pub fn load(path: &Path) -> Result<Capture, String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut reader = Reader::new(0, false);
    reader.feed(&bytes);
    if !reader.error().is_empty() {
        return Err(format!("{}: {}", path.display(), reader.error()));
    }
    if !reader.has_header() {
        return Err(format!("{}: not a voxel profile capture", path.display()));
    }
    Ok(reader.into_capture())
}
