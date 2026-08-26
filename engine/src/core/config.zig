//! Engine-wide constants.
//!
//! Units throughout the engine: metres, seconds, kilograms, radians.
//!
//! Everything under `budget` is allocated up front and never grown -- in
//! `World.init`, or in `Entities.init` for `entities` -- which is what makes the
//! frame loop allocation-free and error-free. Code that hits a budget must
//! choose a behaviour and report it; it cannot return `error.OutOfMemory`.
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
/// Scales the Coulomb limit on rolling and on spin the way the contact's own arm
/// scales sliding friction. At zero, a fragment resting on a single contact
/// rolls and spins for ever. Above about a tenth of a voxel it outweighs the
/// torque that tips a turned fragment onto a face, and small debris freezes at
/// whatever angle it landed at.
pub const angular_friction_radius: f32 = voxel_size * 0.05;

/// Smallest cosine of the angle between two contact normals that still counts
/// as one contact plane, dimensionless. 0.999 is about 2.6 degrees.
///
/// Read by `contacts.reduce`.
pub const manifold_normal_cos: f32 = 0.999;

/// Largest difference between two contact plane offsets that still counts as
/// one contact plane, in metres. A quarter of a voxel, 0.025 m at `voxel_size`
/// 0.1, so two voxel layers of one face never merge.
///
/// Read by `contacts.reduce`.
pub const manifold_plane_tolerance: f32 = voxel_size * 0.25;

/// Separation difference below which two contacts of one plane count as equally
/// deep, in metres. A hundredth of a voxel, 0.001 m at `voxel_size` 0.1.
///
/// `contacts.reduce` orders contacts within this band by identity rather than
/// by depth. See `docs/physics.md`.
pub const manifold_depth_tolerance: f32 = voxel_size * 0.01;

/// How long a body must stay still before it sleeps, in seconds.
pub const sleep_time: f32 = 0.5;

/// How long a body must stay asleep, on top of `sleep_time`, before `World`'s
/// debris phase converts it back to static geometry, in seconds.
///
/// `Body.wake` restarts it, so any disturbance during the window cancels the
/// conversion.
pub const settle_time: f32 = 1.0;

/// How close to the worst overloaded voxel another must be to fail with it, as
/// a fraction of that voxel's overload.
///
/// A whole cross-section carrying the same load fails together at any value
/// above the noise in it. Zero takes the single worst voxel per step; 1 takes
/// everything over its limit. Read by `World`'s collapse phase.
pub const stress_failure_band: f32 = 0.05;

/// Rounds of load levelling within one distance band of a load solve.
///
/// Zero leaves each path to an anchor carrying its own column alone, so a tear
/// walks across a section one voxel at a time. Higher spreads load further
/// across a section, at one pass over the body's voxels each. Read by
/// `voxel/stress.zig`.
pub const stress_share_passes: u32 = 8;

/// Closing speed at which a contact counts as an impact rather than as a body
/// settling, in multiples of the speed gravity adds in one `dt`.
///
/// Doubles as the lowest load scale the impact solve runs at, in the units
/// `stress.Options.scale` takes. Read by `World`'s impact phase.
pub const impact_gravities: f32 = 20.0;
/// Merge groups `World`'s debris phase resolves in one frame.
///
/// Groups beyond it are left for the next frame and counted in
/// `World.Stats.merges_deferred`.
pub const max_merges_per_frame: u32 = 8;

/// Fixed capacities, allocated in `World.init` except `entities`, which
/// `Entities.init` allocates.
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

    /// Maximum contact manifolds one frame's reduction may produce.
    /// `contacts.reduce` discards a plane group past this and increments
    /// `manifolds_dropped`.
    pub const manifolds: usize = 8192;

    /// Maximum manifold points one frame's reduction may keep, which is what
    /// the solver is given. `contacts.reduce` discards a point past this and
    /// increments `points_dropped`.
    pub const manifold_points: usize = manifolds * 2;

    /// Maximum simultaneous entities. `Entities.create` refuses one past this
    /// and increments `entities_dropped`; see `entity/entities.zig`.
    pub const entities: usize = 1024;

    /// Maximum sensor overlap events one `World.step` records. Overlaps past
    /// it are counted in `World.Stats.sensor_events_dropped`.
    pub const sensor_events: usize = 256;

    /// Maximum nodes one BVH over body boxes may hold, which is the `2 * n - 1`
    /// a tree over `bodies` items can need. A build that fills it stops
    /// splitting and emits oversized leaves, counted in `bvh_overflows`; see
    /// `physics/Bvh.zig`.
    pub const bvh_nodes: usize = 2 * bodies;

    /// Maximum debug line segments one frame may submit. A submission past
    /// this is dropped and counted in `debug_lines_dropped`; see
    /// `render/DebugDraw.zig`. Zero when debug drawing is compiled out, which
    /// is a build option rather than a constant here.
    pub const debug_lines: usize = 16384;

    /// Solid voxels `World` reserves stress-solve scratch for. A dirty body
    /// with more than this is left unstressed and counted in
    /// `World.Stats.stress_bodies_skipped`; see `voxel/stress.zig`.
    pub const stress_voxels: usize = 1 << 18;

    /// Bodies the impact phase may fracture in one frame. Impacts past it are
    /// left for a later frame and counted in
    /// `World.Stats.impact_bodies_deferred`.
    pub const impact_bodies: usize = 32;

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
