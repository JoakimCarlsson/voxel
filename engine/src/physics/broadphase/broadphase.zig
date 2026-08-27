//! The broadphase: the spatial index over body boxes, and what it is asked.
//!
//!   Bvh     the tree itself: build, and the box and ray traversals
//!   pairs   pair finding for the narrowphase, and the candidate buffer
//!
//! One tree per frame serves the narrowphase, the CPU query API and -- uploaded
//! verbatim -- the shader's body loop. `query/candidates.zig` is the query
//! API's own candidate step, filtered by layer, kind and handle.
//!
//! Thread safety: a built tree is read-only and may be traversed from any number
//! of threads at once, each with its own output slice.
const std = @import("std");

pub const Bvh = @import("Bvh.zig");
pub const pairs = @import("pairs.zig");

pub const CandidateBuf = pairs.CandidateBuf;

test "every broadphase module is referenced, so its tests are in the test binary" {
    _ = Bvh;
    _ = pairs;
    _ = std;
}
