//! The zones a world reports to a profiler hook.
//!
//! A hook is a [`Hook`] the host installs with `World::set_hook`. Zone ids are
//! small integers the host maps to names: [`ZONE_WORKER_JOB`] is reported by
//! the worker threads of the pool, the others by the thread that steps the
//! world, nested in whatever zone the host has open around the step.

pub use voxel_tasks::{Hook, ZONE_WORKER_JOB};

/// The pair query that finds the contacts to create and destroy.
pub const ZONE_UPDATE_PAIRS: u32 = 1;

/// The narrowphase that refreshes the manifold of every contact.
pub const ZONE_COLLIDE: u32 = 2;

/// Building the solver bodies, preparing the constraints and planning the
/// stages.
pub const ZONE_PREPARE_CONTACTS: u32 = 3;

/// Running the solver stages.
pub const ZONE_SOLVE_CONTACTS: u32 = 4;

/// Sweeping fast bodies against the static shapes and the bullets.
pub const ZONE_CONTINUOUS: u32 = 5;

/// Collecting contact events and impact samples.
pub const ZONE_CONTACT_EVENTS: u32 = 6;
