//! `geometry` is L3: what a voxel region looks like from the outside.
//!
//! It imports `core` and `voxel` and knows nothing about bodies, contacts or
//! rendering.
//!
//! This file is the module's curated public surface.
//!
//! Nothing here meshes: the renderer raymarches the voxel lattice, so there are
//! no vertices and no index buffers.
//!
//! Thread safety: none.
pub const surface = @import("surface.zig");

pub const neighbours = surface.neighbours;

test "every geometry module is referenced, so its tests are in the test binary" {
    _ = surface;
}
