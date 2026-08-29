//! Reading a voxel region: the mip-skipping lattice walk every traversal
//! descends through.
//!
//! Nothing here mutates. `dda` is the CPU twin of the shader's traversal and
//! must agree with it; see AGENTS.md invariant 19.
//!
//! Thread safety: none.
pub const dda = @import("dda.zig");

test "every voxel query module is referenced, so its tests are in the test binary" {
    _ = dda;
}
