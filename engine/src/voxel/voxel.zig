//! `voxel` is L2: sparse voxel storage and the material table. It knows
//! chunks, regions and materials, and nothing about rigid bodies, contacts or
//! rendering.
//!
//! This file is the module's curated public surface.
//!
//!   chunk     dim^3 voxels in three views: materials, occupancy, mip
//!   region    chunk coordinate -> chunk, backed by a shared pool
//!   material  the material table and its property groups
//!   edit      voxel writes on a region, in its own local space
//!   queries   the mip-skipping lattice walk and occupancy sampling
//!
//! Coordinates are *world voxel* coordinates: unbounded in every direction,
//! including negative. Absent chunks read as air, so reading anywhere is legal.
//!
//! Thread safety: none.
pub const Chunk = @import("chunk.zig");
pub const Grid = @import("region.zig");
pub const material = @import("material.zig");
pub const edit = @import("edit.zig");
pub const queries = @import("queries/queries.zig");

pub const dda = queries.dda;

test "every voxel module is referenced, so its tests are in the test binary" {
    _ = Chunk;
    _ = Grid;
    _ = material;
    _ = edit;
    _ = queries;
}
