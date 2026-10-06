//! The logic of the engine loop that needs neither a window nor a scene: the
//! run options a command line selects, the per-frame timing, how many fixed
//! physics steps a frame owes, and the frame loop that sequences a host's
//! phases.

mod clock;
mod frame_loop;
mod options;

pub use clock::{FrameClock, FrameTiming, StepMode, StepPlan};
pub use frame_loop::{Io, LoopConfig, LoopError, LoopHost, NO_EVENT, Op, Zone, run_frame_loop};
pub use options::{RunOptions, parse_run_options};
