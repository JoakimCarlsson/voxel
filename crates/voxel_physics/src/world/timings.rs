//! Wall-clock timings of the phases of a step.

use std::time::Instant;

/// Wall-clock milliseconds spent in each phase of the last step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timings {
    /// The whole step.
    pub step_ms: f64,
    /// Body changes, static body sync and proxy refresh.
    pub broad_phase_ms: f64,
    /// Pair queries and contact creation.
    pub pairs_ms: f64,
    /// Applying touching changes to islands and the graph.
    pub state_ms: f64,
    /// Narrowphase.
    pub collide_ms: f64,
    /// Building bodies and preparing constraints.
    pub prepare_ms: f64,
    /// Substeps and restitution.
    pub solve_ms: f64,
    /// Writing solver results back.
    pub store_ms: f64,
    /// Continuous collision.
    pub continuous_ms: f64,
    /// Continuous collision and contact events.
    pub finish_ms: f64,
    /// Sleep timers and islands going to sleep.
    pub sleep_ms: f64,
}

/// Step duration, its reciprocal and the solver substep length.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct StepTime {
    /// Step length in seconds.
    pub dt: f32,
    /// Reciprocal of the step length.
    pub inv_dt: f32,
    /// Substep length in seconds.
    pub h: f32,
}

/// Returns the milliseconds elapsed since a mark.
pub(crate) fn elapsed_ms(mark: Instant) -> f64 {
    mark.elapsed().as_secs_f64() * 1000.0
}
