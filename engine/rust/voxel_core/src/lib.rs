//! The logic of the engine loop that needs neither a window nor a scene: the
//! run options a command line selects, the per-frame timing, and how many
//! fixed physics steps a frame owes.

mod clock;
mod options;

pub use clock::{FrameClock, FrameTiming, StepMode, StepPlan};
pub use options::{RunOptions, parse_run_options};
