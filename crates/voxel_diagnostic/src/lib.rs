//! Profiling for the engine: a process-wide table of interned names, a frame
//! recorder that writes CPU, GPU and worker zones and counters to a capture
//! file, the thread binding the zone scopes use, and the reader, statistics
//! and trace export of the capture file.

pub mod active;
pub mod capture;
pub mod format;
pub mod model;
pub mod names;
pub mod recorder;
pub mod workers;

pub use model::{Capture, Counter, Frame, Track, Zone};
pub use recorder::FrameProfiler;
