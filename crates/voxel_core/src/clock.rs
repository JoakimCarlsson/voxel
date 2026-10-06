//! Frame timing and fixed-step planning.

use std::time::Instant;

/// The longest delta a frame reports, so a stall does not become a leap.
const MAX_DELTA_SECONDS: f32 = 0.25;

/// The delta of a headless or fixed-frame-time frame.
const HEADLESS_STEP_SECONDS: f32 = 1.0 / 60.0;

/// The timing of one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameTiming {
    /// Seconds since the previous frame.
    pub delta_seconds: f32,
    /// Seconds since the first frame.
    pub elapsed_seconds: f64,
    /// Frames before this one.
    pub frame_index: u64,
}

/// How the fixed-step simulation advances this frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepMode {
    /// Nothing simulates, as in the editor.
    Idle,
    /// Simulation is paused; the caller may single-step.
    Paused {
        /// Single steps requested.
        single_steps: u32,
    },
    /// Simulation follows the clock.
    Running,
}

/// How many fixed steps a frame runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepPlan {
    /// Fixed steps to run.
    pub steps: u32,
    /// Single steps consumed, to subtract from the request.
    pub consumed_single_steps: u32,
    /// How far between the last step and the next the frame is, in `[0, 1]`.
    pub alpha: f32,
}

/// The frame counter and fixed-step accumulator of the engine loop.
#[derive(Debug)]
pub struct FrameClock {
    /// When the first frame began.
    start: Instant,
    /// When the previous frame began.
    previous: Instant,
    /// Frames begun.
    frame_index: u64,
    /// Time owed to the fixed step.
    accumulator: f32,
    /// Whether every frame advances by [`HEADLESS_STEP_SECONDS`].
    fixed: bool,
}

impl FrameClock {
    /// Starts the clock; `fixed` makes every frame a fixed delta.
    pub fn new(fixed: bool) -> Self {
        let now = Instant::now();
        Self {
            start: now,
            previous: now,
            frame_index: 0,
            accumulator: 0.0,
            fixed,
        }
    }

    /// Begins a frame and returns its timing.
    pub fn begin_frame(&mut self) -> FrameTiming {
        let now = Instant::now();
        let index = self.frame_index;
        self.frame_index += 1;
        let timing = if self.fixed {
            FrameTiming {
                delta_seconds: HEADLESS_STEP_SECONDS,
                elapsed_seconds: index as f64 * f64::from(HEADLESS_STEP_SECONDS),
                frame_index: index,
            }
        } else {
            FrameTiming {
                delta_seconds: (now.duration_since(self.previous).as_secs_f64() as f32)
                    .min(MAX_DELTA_SECONDS),
                elapsed_seconds: now.duration_since(self.start).as_secs_f64(),
                frame_index: index,
            }
        };
        self.previous = now;
        timing
    }

    /// Frames begun so far.
    pub const fn frames(&self) -> u64 {
        self.frame_index
    }

    /// Decides how many fixed steps of `step` seconds this frame owes, at most
    /// `max_steps`.
    pub fn plan_steps(
        &mut self,
        delta_seconds: f32,
        step: f32,
        max_steps: u32,
        mode: StepMode,
    ) -> StepPlan {
        match mode {
            StepMode::Idle => {
                self.accumulator = 0.0;
                StepPlan {
                    steps: 0,
                    consumed_single_steps: 0,
                    alpha: 1.0,
                }
            }
            StepMode::Paused { single_steps } => {
                self.accumulator = 0.0;
                let steps = single_steps.min(max_steps);
                StepPlan {
                    steps,
                    consumed_single_steps: steps,
                    alpha: 1.0,
                }
            }
            StepMode::Running => {
                self.accumulator += delta_seconds;
                let pending = (self.accumulator / step).floor() as u32;
                let steps = pending.min(max_steps);
                self.accumulator = (self.accumulator - steps as f32 * step).min(step);
                StepPlan {
                    steps,
                    consumed_single_steps: 0,
                    alpha: (self.accumulator / step).clamp(0.0, 1.0),
                }
            }
        }
    }
}
