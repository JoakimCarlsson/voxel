//! Debug controls and the statistics of the most recent step.

use voxel_math::Vec3;

/// Pause and single-step controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Debug {
    /// Whether stepping is paused.
    pub paused: bool,
    /// Steps to run while paused.
    pub single_steps: u32,
}

/// Counters describing the most recent step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    /// Seconds the body that has been awake longest has been awake.
    pub longest_awake_seconds: f32,
    /// Awake bodies that have been awake for at least
    /// [`LONG_AWAKE_SECONDS`].
    pub long_awake_bodies: u32,
    /// Awake bodies that are still moving fast enough to stay awake.
    pub moving_bodies: u32,
    /// Speed of the fastest awake body in metres per second.
    pub fastest_speed: f32,
    /// Bodies in the largest awake island.
    pub largest_island: u32,
    /// Awake bodies that may not sleep, which hold their whole island awake.
    pub bodies_that_cannot_sleep: u32,
    /// Awake islands that lost a contact and have not been split since.
    pub islands_awaiting_split: u32,
    /// Where the awake body that moves most, by its sleep velocity, is. It is
    /// the body that keeps its island awake, so this says where to look.
    pub busiest_body_position: Vec3,
    /// The sleep velocity of that body in metres per second.
    pub busiest_body_speed: f32,
    /// Solid cells of that body when it holds voxels, zero otherwise.
    pub busiest_body_cells: u32,
}

/// Seconds awake after which a body counts in [`Stats::long_awake_bodies`].
pub const LONG_AWAKE_SECONDS: f32 = 10.0;
