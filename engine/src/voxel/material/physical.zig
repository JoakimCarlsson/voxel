//! Bulk properties of a material: what it is made of, before anything touches it.
//!
//! Thread safety: none needed. Every declaration here is comptime data or a
//! pure function of it.
const std = @import("std");
const material = @import("../material.zig");

pub const Physical = struct {
    /// Density in kg/m^3, >= 0. Zero means massless, which only air should be.
    /// Read by `Body.recomputeMass`.
    density: f32 = 0,

    /// Load a voxel can carry before failing, in units of the weight of one
    /// voxel of the same material. Dimensionless and >= 0.
    ///
    /// Read by `voxel/stress.zig`, which fails a voxel carrying more than this.
    /// Zero means the material opts out and never fails under load, so the
    /// default leaves a new row alone.
    strength: f32 = 0,
};

/// Density for a voxel index, in kg/m^3. Air and unknown indices give 0.
pub fn density(index: u8) f32 {
    return material.get(index).physical.density;
}

/// Strength for a voxel index. Air and unknown indices give 0.
pub fn strength(index: u8) f32 {
    return material.get(index).physical.strength;
}

test "air is massless and solids are not" {
    try std.testing.expectEqual(@as(f32, 0), density(material.air));
    try std.testing.expectEqual(@as(f32, 0), density(200));
    try std.testing.expect(density(material.concrete) > 0);
    try std.testing.expect(strength(material.concrete) > strength(material.wood));
}
