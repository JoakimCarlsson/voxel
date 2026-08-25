//! Engine-wide constants.
//!
//! Units throughout the engine: metres, seconds, kilograms, radians.
//!
//! Everything under `budget` is allocated in `World.init` and never grown, which
//! is what makes the frame loop allocation-free and error-free. Code that hits a
//! budget must choose a behaviour and report it; it cannot return
//! `error.OutOfMemory`.
//!
//! These are compile-time constants, and changing one changes simulation
//! results. A recorded scene is only comparable against a build with the same
//! values. `max_workers` is the exception: it bounds a fan-out, and the frame
//! produces the same numbers however many workers run it.

/// Edge length of one voxel, in metres.
///
/// Scales the whole engine: memory per unit volume goes as the inverse cube,
/// contacts per unit contact area as the inverse square.
pub const voxel_size: f32 = 0.1;

/// Gravitational acceleration along +Y, in m/s^2. Negative points down.
pub const gravity: f32 = -9.81;

/// Fixed simulation timestep, in seconds.
///
/// The engine does not support a variable timestep: a slow frame simulates the
/// same `dt` as a fast one.
pub const dt: f32 = 1.0 / 60.0;

/// Solver substeps per frame. See `physics/solver.zig`.
///
/// Solver cost is linear in this. `contact_hertz` must stay well below
/// `substeps / (2 * dt)` or the constraint becomes unstable.
pub const substeps: u32 = 8;

/// Contact constraint stiffness, in Hz. Higher is stiffer and less stable.
pub const contact_hertz: f32 = 30.0;

/// Contact constraint damping ratio, dimensionless. 1 is critically damped.
pub const contact_damping: f32 = 5.0;

/// Approach speed below which a contact does not bounce, in m/s.
///
/// Restitution itself is per material; see `voxel/material.zig`. This is the
/// cutoff that keeps a resting contact from bouncing on its own numerical
/// noise. Lowering it makes light bodies jitter instead of settling.
pub const restitution_threshold: f32 = 0.5;

/// Linear speed below which a body counts as still, in m/s.
pub const sleep_linear: f32 = 0.05;

/// Angular speed below which a body counts as still, in rad/s.
pub const sleep_angular: f32 = 0.1;

/// Lever arm for friction against rotation at a contact, in metres.
///
/// A contact is one voxel face pressed against a surface, so half a voxel is
/// that face's outer radius. Scales the Coulomb limit on rolling and on spin the
/// way the contact's own arm scales sliding friction. At zero, a fragment
/// resting on a single contact rolls and spins for ever.
pub const angular_friction_radius: f32 = voxel_size * 0.5;

/// How long a body must stay still before it sleeps, in seconds.
pub const sleep_time: f32 = 0.5;

/// How long a body must stay asleep, on top of `sleep_time`, before `World`'s
/// debris phase converts it back to static geometry, in seconds.
///
/// Separate from `sleep_time` because the two answer different questions.
/// Sleeping is reversible and cheap to get wrong; converting to static changes
/// what the body *is*, so it waits out a second window in which any disturbance
/// -- an impulse from a neighbour, an edit -- resets it through `Body.wake`.
pub const settle_time: f32 = 1.0;

/// Merge groups `World`'s debris phase resolves in one frame.
///
/// A cap on a per-frame spike, not a limit on how much can ever merge: the
/// groups that do not fit are left for the next frame and counted in
/// `World.Stats.merges_deferred`, per the budget rule above.
pub const max_merges_per_frame: u32 = 8;

/// Fixed capacities, all allocated in `World.init`.
///
/// Reaching one is not an error: the code that hits it picks a behaviour and
/// records it in the frame stats, so truncation shows up in the profile output
/// instead of being silent.
pub const budget = struct {
    /// Maximum simultaneous bodies, static and dynamic.
    pub const bodies: usize = 4096;

    /// Maximum simultaneous dynamic bodies. `World.collapse` refuses to create
    /// a fragment beyond this and increments `fragments_dropped`.
    pub const fragments: usize = 1024;

    /// Maximum contacts per frame. `contacts.generate` discards the excess and
    /// increments `dropped`.
    pub const contacts: usize = 65536;

    /// Chunks preallocated in the shared pool. The pool still grows on demand;
    /// this only avoids the first allocations.
    pub const chunks: usize = 4096;
};

/// Most tasks a parallel phase of the frame may fan out into.
///
/// A cap, not a count: `World.useThreads` takes the number to use and clamps it
/// here. Worker count changes performance only, never results.
pub const max_workers: u32 = 16;

/// Volume of one voxel, in cubic metres.
pub inline fn voxelVolume() f32 {
    return voxel_size * voxel_size * voxel_size;
}
