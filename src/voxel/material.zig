//! Material table.
//!
//! A voxel stores one `u8`: an index into `table`. Index 0 is air and means
//! empty; every other index is solid. Out-of-range indices resolve to air
//! rather than reading past the table, so a corrupt voxel cannot crash a lookup.
//!
//! Indices are persistent data: voxels store them, so entries may be appended
//! but must not be reordered.
const std = @import("std");

pub const Material = struct {
    /// Display name. Not used for lookup.
    name: []const u8,

    /// Density in kg/m^3. Zero means massless, which only air should be.
    density: f32,

    /// Load a voxel can carry before failing, in units of the weight of one
    /// voxel of the same material. Dimensionless, and unused until the stress
    /// model exists.
    strength: f32,
};

/// Empty space. Always index 0; `Chunk` and `Grid` treat it as "no voxel".
pub const air: u8 = 0;
pub const concrete: u8 = 1;
pub const wood: u8 = 2;

pub const table = [_]Material{
    .{ .name = "air", .density = 0, .strength = 0 },
    .{ .name = "concrete", .density = 2400, .strength = 400 },
    .{ .name = "wood", .density = 500, .strength = 120 },
};

/// Look up a material by voxel index. Out-of-range indices return air.
pub fn get(index: u8) Material {
    return if (index < table.len) table[index] else table[0];
}

/// Density for a voxel index, in kg/m^3. Air and unknown indices give 0.
pub fn density(index: u8) f32 {
    return get(index).density;
}

/// Strength for a voxel index. Air and unknown indices give 0.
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
