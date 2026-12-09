//! The physics world: body storage and accessors, the step and its phase
//! functions, spatial queries, bookkeeping records, shape resolution, timings
//! and diagnostics.
//!
//! The world is [`World`], the debug controls and step statistics are
//! [`struct@Debug`] and [`Stats`], and the wall-clock phase times are [`Timings`]; the
//! solver has its own `solver::Timings`, told apart by module path.

mod bookkeeping;
mod diagnostics;
mod phases;
mod queries;
mod resolve;
mod state;
mod step;
mod timings;

pub(crate) use bookkeeping::{BodyRecord, ContactLink, Island, SleepingSet};
pub use diagnostics::{Debug, LONG_AWAKE_SECONDS, Stats};
pub(crate) use phases::{BodyProxies, destroy_proxies};
pub(crate) use resolve::ShapeLookup;
pub use state::{Workers, World};
pub(crate) use state::{busy_after, step_pool};
pub use timings::Timings;
pub(crate) use timings::{StepTime, elapsed_ms};
