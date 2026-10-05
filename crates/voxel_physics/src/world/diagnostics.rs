//! Debug controls and the statistics of the most recent step.

/// Pause and single-step controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Debug {
    /// Whether stepping is paused.
    pub paused: bool,
    /// Steps to run while paused.
    pub single_steps: u32,
}

/// Counters describing the most recent step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Bodies in the awake set.
    pub awake_bodies: u32,
    /// Bodies in sleeping sets.
    pub sleeping_bodies: u32,
    /// Bodies that are not simulated.
    pub inactive_bodies: u32,
    /// Static bodies.
    pub static_bodies: u32,
    /// Pairs the broadphase reported.
    pub broad_phase_pairs: u32,
    /// Contacts that are touching.
    pub touching_contacts: u32,
    /// Contact points in touching contacts.
    pub contact_points: u32,
    /// Awake islands.
    pub islands: u32,
    /// Contacts reused without the narrowphase.
    pub recycled_contacts: u32,
    /// Constraint graph colours in use.
    pub contact_colors: u32,
    /// Solver lanes in use.
    pub solver_lanes: u32,
    /// Contacts that found no colour.
    pub overflow_contacts: u32,
}
