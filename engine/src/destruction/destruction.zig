//! `destruction` is L5: what happens to voxels when they break.
//!
//! It imports `core`, `jobs`, `voxel`, `geometry` and `physics`, and knows
//! nothing about the frame: `simulation/` sequences these phases.
//!
//! This file is the module's curated public surface.
//!
//!   damage        world-space voxel removal on a body
//!   connectivity  6-connected component labelling over a region
//!   cohesion      how far each material holds itself from its support
//!   fracture      what a relabelled body splits into
//!   impact        breaking material where this frame's contacts exceeded it
//!   debris        support, merge and settle, in that order
//!   scratch       the per-frame storage these phases reuse
//!
//! Thread safety: none.
pub const damage = @import("damage.zig");
pub const connectivity = @import("connectivity.zig");
pub const cohesion = @import("cohesion.zig");
pub const fracture = @import("fracture.zig");
pub const impact = @import("impact.zig");
pub const debris = @import("debris.zig");
pub const support = @import("support.zig");
pub const rubble = @import("rubble.zig");
pub const merge = @import("merge.zig");
pub const resample = @import("resample.zig");
pub const settle = @import("settle.zig");
pub const Scratch = @import("scratch.zig");

test "every destruction module is referenced, so its tests are in the test binary" {
    _ = damage;
    _ = connectivity;
    _ = cohesion;
    _ = fracture;
    _ = impact;
    _ = debris;
    _ = support;
    _ = rubble;
    _ = merge;
    _ = resample;
    _ = settle;
    _ = Scratch;
}
