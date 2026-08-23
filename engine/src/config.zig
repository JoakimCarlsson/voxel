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

/// Coulomb friction coefficient, dimensionless. Applies to every material.
pub const friction: f32 = 0.6;

/// Coefficient of restitution, dimensionless. Zero means contacts do not bounce.
pub const restitution: f32 = 0.0;

/// Linear speed below which a body counts as still, in m/s.
pub const sleep_linear: f32 = 0.05;

/// Angular speed below which a body counts as still, in rad/s.
pub const sleep_angular: f32 = 0.1;

/// How long a body must stay still before it sleeps, in seconds.
pub const sleep_time: f32 = 0.5;

/// Smallest component the collapse pass will turn into a body, in voxels.
///
/// Smaller components are deleted and counted as `dust_voxels`. Lowering this
/// raises body count sharply, and small bodies are the ones that struggle to
/// sleep.
pub const min_fragment_voxels: u32 = 4;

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
