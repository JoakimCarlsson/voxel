//! The material table. A voxel stores one byte: an index into this.
//!
//! v0.1 uses a single solid material, but the indirection is here from the
//! start because density and strength are per-material and the stress model
//! reads `strength` per voxel.
const std = @import("std");

pub const Material = struct {
    name: []const u8,
    /// kg/m^3.
    density: f32,
    /// Stress a voxel can carry before it fails, in multiples of the load one
    /// voxel of its own material exerts. Dimensionless on purpose: this is a
    /// tuning number, not a physical one.
    strength: f32,
};

pub const air: u8 = 0;
pub const concrete: u8 = 1;
pub const wood: u8 = 2;

pub const table = [_]Material{
    .{ .name = "air", .density = 0, .strength = 0 },
    .{ .name = "concrete", .density = 2400, .strength = 400 },
    .{ .name = "wood", .density = 500, .strength = 120 },
};

pub fn get(index: u8) Material {
    return if (index < table.len) table[index] else table[0];
}

pub fn density(index: u8) f32 {
    return get(index).density;
}

pub fn strength(index: u8) f32 {
    return get(index).strength;
}

test "air is index zero and massless" {
    try std.testing.expectEqual(@as(u8, 0), air);
    try std.testing.expectEqual(@as(f32, 0), density(air));
    // Out-of-range indices fall back to air rather than reading past the table.
    try std.testing.expectEqual(@as(f32, 0), density(200));
}

test "solid materials have mass and strength" {
    try std.testing.expect(density(concrete) > 0);
    try std.testing.expect(strength(concrete) > strength(wood));
}
