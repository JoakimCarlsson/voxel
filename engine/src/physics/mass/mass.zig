//! Mass properties of a voxel region, and the world-space form the solver uses.
//!
//! This file is the stage's curated surface; read it first.
//!
//! Thread safety: none.
pub const properties = @import("properties.zig");

pub const Properties = properties.Properties;
pub const fromGrid = properties.fromGrid;
pub const invInertiaWorld = properties.invInertiaWorld;

test "every mass module is referenced, so its tests are in the test binary" {
    _ = properties;
}
