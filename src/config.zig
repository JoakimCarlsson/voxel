//! Engine-wide constants and budgets.
//!
//! The budgets are not tuning knobs bolted on later. Every one of them is
//! allocated up front in `World.init`, which is what lets the frame loop be
//! allocation-free and error-free. Exceeding a budget is a design decision
//! (recycle, merge, drop) made at the call site, never an `error.OutOfMemory`.

/// Edge length of one voxel, in metres. 0.1 m: small enough that debris reads
/// as rubble, large enough that a building is not a gigabyte.
pub const voxel_size: f32 = 0.1;

pub const gravity: f32 = -9.81;

/// Fixed simulation timestep.
pub const dt: f32 = 1.0 / 60.0;

/// Substeps per frame. Substepping rather than solver iterations, following
/// Catto's Solver2D findings (TGS Soft) and Gustafsson's newer engine: more
/// stable for the high mass ratios and deep piles that rubble produces.
pub const substeps: u32 = 8;

/// Soft-constraint contact parameters, in Hz and dimensionless damping.
pub const contact_hertz: f32 = 30.0;
pub const contact_damping: f32 = 5.0;

/// Coulomb friction coefficient.
pub const friction: f32 = 0.6;

/// Restitution is deliberately zero: rubble does not bounce.
pub const restitution: f32 = 0.0;

/// A body may sleep once its motion stays under these for `sleep_time`.
pub const sleep_linear: f32 = 0.05;
pub const sleep_angular: f32 = 0.1;
pub const sleep_time: f32 = 0.5;

/// Fragments smaller than this are dust: they are removed rather than
/// simulated. Without this, every collapse leaks hundreds of single-voxel
/// bodies that never sleep.
pub const min_fragment_voxels: u32 = 4;

pub const budget = struct {
    /// Maximum simultaneous bodies, static and dynamic.
    pub const bodies: usize = 4096;
    /// Maximum live dynamic fragments. A hard cap, per the design.
    pub const fragments: usize = 1024;
    /// Maximum contacts per frame.
    pub const contacts: usize = 65536;
    /// Chunks preallocated in the pool.
    pub const chunks: usize = 4096;
};

/// Convert a voxel count to metres cubed.
pub inline fn voxelVolume() f32 {
    return voxel_size * voxel_size * voxel_size;
}
