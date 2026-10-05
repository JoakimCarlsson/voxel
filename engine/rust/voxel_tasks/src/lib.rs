//! Job system and thread pool.
//!
//! The pool lives in [`pool`] as [`pool::Pool`]; the crate root re-exports it
//! as [`Pool`], and no item repeats the name of its module or of this crate.
//!
//! [`Pool`] is a fixed set of spinning worker threads that run one job at a
//! time, with the semantics of the C++ engine's task pool: the calling thread
//! takes part as worker zero, workers spin briefly and then park between jobs,
//! and [`Pool::parallel_for`] hands out blocks through an atomic counter.
//! Stage synchronisation inside a job (stage counters, barriers) is not part of
//! the pool: the job itself builds it from atomics and [`Pool::relax`].

#![allow(
    unsafe_code,
    clippy::undocumented_unsafe_blocks,
    reason = "the pool erases a job closure behind a raw pointer and shares it with its workers"
)]

pub mod pool;

pub use pool::{Hook, Pool, ZONE_WORKER_JOB};
