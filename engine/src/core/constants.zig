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

/// Solver substeps per frame. See `physics/solver/`.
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

/// Closing speed below which a contact does no damage, in m/s.
///
/// Read by `destruction/impact.zig`. A resting or sliding contact sits below it
/// however much load it carries, which is what keeps a settled structure from
/// grinding itself away; raising it makes only faster collisions break material.
pub const impact_speed_min: f32 = 2.0;

/// Distance from an impact at which the blow's stress has halved, in metres.
///
/// Read by `destruction/impact.zig`, which spreads a contact's force over the
/// lattice as `force / (1 + (r/this)^2)` and fails each voxel against its own
/// material. Larger spreads the blow further and makes wider, shallower craters;
/// smaller concentrates it into a puncture.
pub const impact_stress_radius: f32 = voxel_size * 1.5;

/// Largest sphere one impact site may carve, in metres.
///
/// Bounds both the crater a single collision leaves and the cost of the phase,
/// which is O(the carved volume).
pub const impact_radius_max: f32 = voxel_size * 4.0;

/// Voxels the largest impact crater's bounding box can hold.
///
/// Sizes the scratch `destruction/impact.zig` lists a crater into, so the phase
/// neither allocates nor has a truncation case. Derived from
/// `impact_radius_max`: the box a sphere of that radius covers is never wider
/// than its diameter plus two voxels, whatever its centre falls on.
pub const impact_crater_voxels: usize = blk: {
    const span: usize = @as(usize, @intFromFloat(2.0 * impact_radius_max / voxel_size)) + 2;
    break :blk span * span * span;
};

/// Speed a broken chunk leaves the surface at, as a fraction of the closing
/// speed of the contact that broke it.
///
/// Read by `destruction/impact.zig`. The impulse that shattered the material
/// also threw it, and none of that is tracked through the solve, so this is the
/// one number standing in for it. At zero a chunk simply drops away from what it
/// broke off, carrying that body's own velocity and nothing more.
pub const impact_debris_kick: f32 = 0.3;

/// Linear speed below which a body counts as still, in m/s.
///
/// One of the two stillness tests in `Body.updateSleep`; either passing is
/// enough. This is the one that catches a body creeping: a pile flows for a long
/// time at a speed too low to see, and a displacement test measured over
/// `sleep_time` keeps growing until it trips, so on this test alone a heap took
/// four times as long to settle.
pub const sleep_linear: f32 = 0.05;

/// Angular speed below which a body counts as still, in rad/s. See
/// `sleep_linear`.
pub const sleep_angular: f32 = 0.1;

/// Distance a body's furthest point may drift and still count as still, in
/// metres.
///
/// The other stillness test, and the one that catches a body *jittering*: a pile
/// never fully converges, so a resting body keeps a small oscillating velocity
/// for ever and the speed tests above read that as motion. An oscillation goes
/// nowhere, so measuring displacement from an anchor sees through it. Jolt's
/// sleep test spheres are the same idea; see `docs/physics.md`.
///
/// Neither test alone is enough, and they fail on opposite scenes: jitter is fast
/// but goes nowhere, creep is slow but does not stop. A body has to fail both to
/// be counted as moving.
///
/// A fiftieth of a voxel, 2 mm at `voxel_size` 0.1. Measured on the demo scene, a
/// resting body drifts under 0.4 mm. Ten times larger and a voxel tipping onto
/// its face freezes on its corner instead.
pub const sleep_drift: f32 = voxel_size * 0.02;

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
/// Read by `manifold.reduce`.
pub const manifold_normal_cos: f32 = 0.999;

/// Largest difference between two contact plane offsets that still counts as
/// one contact plane, in metres. A quarter of a voxel, 0.025 m at `voxel_size`
/// 0.1, so two voxel layers of one face never merge.
///
/// Read by `manifold.reduce`.
pub const manifold_plane_tolerance: f32 = voxel_size * 0.25;

/// Separation difference below which two contacts of one plane count as equally
/// deep, in metres. A hundredth of a voxel, 0.001 m at `voxel_size` 0.1.
///
/// `manifold.reduce` orders contacts within this band by identity rather than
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

    /// Maximum contacts per frame. `narrowphase.generate` discards the excess and
    /// increments `dropped`.
    pub const contacts: usize = 65536;

    /// Maximum contact manifolds one frame's reduction may produce.
    /// `manifold.reduce` discards a plane group past this and increments
    /// `manifolds_dropped`.
    pub const manifolds: usize = 8192;

    /// Maximum manifold points one frame's reduction may keep, which is what
    /// the solver is given. `manifold.reduce` discards a point past this and
    /// increments `points_dropped`.
    pub const manifold_points: usize = manifolds * 2;

    /// Impact sites one frame may carve. `destruction/impact.zig` counts a site
    /// past this in `impacts_dropped` and leaves the material intact.
    pub const impacts: u32 = 512;

    /// Rubble bodies one frame's impacts may create. A chunk past this is still
    /// broken off the surface, but is deleted rather than becoming a body, and
    /// counted in `debris_dropped`. Well below `fragments`, because one frame of
    /// a large collision would otherwise fill the dynamic budget on its own.
    pub const impact_debris: u32 = 96;

    /// Maximum simultaneous entities. `Entities.create` refuses one past this
    /// and increments `entities_dropped`; see `simulation/entities.zig`.
    pub const entities: usize = 1024;

    /// Maximum sensor overlap events one `World.step` records. Overlaps past
    /// it are counted in `World.Stats.sensor_events_dropped`.
    pub const sensor_events: usize = 256;

    /// Maximum nodes one BVH over body boxes may hold, which is the `2 * n - 1`
    /// a tree over `bodies` items can need. A build that fills it stops
    /// splitting and emits oversized leaves, counted in `bvh_overflows`; see
    /// `physics/collision/broadphase/bvh.zig`.
    pub const bvh_nodes: usize = 2 * bodies;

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
