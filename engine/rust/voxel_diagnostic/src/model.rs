//! The zones, counters and frames of a capture.

/// The timeline a zone belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Track {
    /// The frame thread.
    Cpu,
    /// The graphics device.
    Gpu,
    /// A thread that is not the frame thread.
    Worker,
}

/// A timed zone, nested through its parent index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    /// Interned name id.
    pub name: u32,
    /// Index of the parent zone in the same list, or -1 for a root.
    pub parent: i32,
    /// Start in milliseconds since the frame began.
    pub begin_ms: f64,
    /// Length in milliseconds.
    pub duration_ms: f64,
}

/// A named value sampled in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counter {
    /// Interned name id.
    pub name: u32,
    /// The sampled value.
    pub value: f64,
}

/// The zones and counters recorded for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Frame number.
    pub index: u64,
    /// Start in milliseconds since the capture began.
    pub begin_ms: f64,
    /// Length in milliseconds.
    pub duration_ms: f64,
    /// Zones of the frame thread.
    pub cpu: Vec<Zone>,
    /// Zones of the graphics device.
    pub gpu: Vec<Zone>,
    /// Zones of the other threads.
    pub workers: Vec<Zone>,
    /// Counters sampled in the frame.
    pub counters: Vec<Counter>,
    /// Whether the frame is flagged as warmup.
    pub warmup: bool,
}

impl Frame {
    /// The span covered by the root GPU zones, 0 when there are none.
    pub fn gpu_ms(&self) -> f64 {
        let mut begin = f64::MAX;
        let mut end = 0.0_f64;
        for zone in self.gpu.iter().filter(|zone| zone.parent < 0) {
            begin = begin.min(zone.begin_ms);
            end = end.max(zone.begin_ms + zone.duration_ms);
        }
        if end > begin { end - begin } else { 0.0 }
    }
}

/// A loaded capture: the name table, the startup frame and the frames.
#[derive(Clone, Debug, Default)]
pub struct Capture {
    /// Name texts by id.
    pub names: Vec<String>,
    /// The startup frame, when the capture has one.
    pub startup: Option<Frame>,
    /// The frames in file order.
    pub frames: std::collections::VecDeque<Frame>,
}

impl Capture {
    /// The name for an id, or `?` when out of range.
    pub fn name(&self, id: u32) -> &str {
        self.names.get(id as usize).map_or("?", String::as_str)
    }
}
