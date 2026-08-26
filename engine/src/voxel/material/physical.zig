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
    /// Read by `voxel/stress.zig` for a standing load. Zero means the material
    /// is never checked and never fails.
    strength: f32 = 0,

    /// Multiplier on `strength` when the load arrives suddenly rather than
    /// standing on the voxel. Dimensionless and >= 0; 1 means a collision is no
    /// different from a shelf.
    ///
    /// Above 1 for anything that gives before it breaks -- leaves, cloth,
    /// rubber, a metal that dents. Below 1 for anything brittle, where a blow
    /// does what a slow load of the same size would not. Read by
    /// `voxel/stress.zig` through `strengthUnder`.
    toughness: f32 = 1,
};

/// Whether a load stands on a voxel or arrives all at once.
pub const Load = enum {
    /// Weight resting on the voxel, as in `World`'s collapse phase.
    standing,
    /// A collision arresting the body, as in `World`'s impact phase.
    sudden,
};

/// Density for a voxel index, in kg/m^3. Air and unknown indices give 0.
pub fn density(index: u8) f32 {
    return material.get(index).physical.density;
}

/// Strength for a voxel index under a standing load. Air and unknown indices
/// give 0.
pub fn strength(index: u8) f32 {
    return material.get(index).physical.strength;
}

/// Toughness multiplier for a voxel index. Air and unknown indices give 1.
pub fn toughness(index: u8) f32 {
    return material.get(index).physical.toughness;
}

/// Load a voxel index carries before failing under `load`, in the units
/// `strength` is stated in. Air and unknown indices give 0.
pub fn strengthUnder(index: u8, load: Load) f32 {
    const m = material.get(index).physical;
    return switch (load) {
        .standing => m.strength,
        .sudden => m.strength * m.toughness,
    };
}

test "air is massless and solids are not" {
    try std.testing.expectEqual(@as(f32, 0), density(material.air));
    try std.testing.expectEqual(@as(f32, 0), density(200));
    try std.testing.expect(density(material.concrete) > 0);
    try std.testing.expect(strength(material.concrete) > strength(material.wood));
}

test "a standing load and a sudden one are separate numbers" {
    try std.testing.expectEqual(strength(material.concrete), strengthUnder(material.concrete, .standing));
    try std.testing.expectEqual(@as(f32, 0), strengthUnder(material.air, .sudden));
    try std.testing.expectEqual(@as(f32, 0), strengthUnder(200, .sudden));

    try std.testing.expect(strengthUnder(material.leaves, .sudden) > strengthUnder(material.leaves, .standing));
    try std.testing.expect(strengthUnder(material.glass, .sudden) < strengthUnder(material.glass, .standing));
    try std.testing.expect(strength(material.leaves) < strength(material.glass));
    try std.testing.expect(strengthUnder(material.leaves, .sudden) > strengthUnder(material.glass, .sudden));
}

test "every solid material has a usable toughness" {
    for (material.table, 0..) |m, i| {
        if (i == material.air) continue;
        try std.testing.expect(m.physical.toughness > 0);
    }
    try std.testing.expectEqual(@as(f32, 1), toughness(material.air));
    try std.testing.expectEqual(@as(f32, 1), toughness(200));
}
