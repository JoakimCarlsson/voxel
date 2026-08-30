//! How a material behaves where two bodies touch.
//!
//! # Combining a pair
//!
//! A contact touches one material on each side, so neither coefficient is used
//! alone. Friction is the geometric mean, so a slippery surface drags a grippy
//! one towards it; restitution is the larger of the two, so the bouncier surface
//! wins. Both rules are symmetric, and both read a table built at compile time,
//! so a contact pays a lookup rather than a square root.
//!
//! `physics/collision/narrowphase/narrowphase.zig` resolves the pair once per contact at generation time.
//! The ground plane has no material, and a contact against it carries the body's
//! own coefficients, uncombined.
//!
//! Thread safety: none needed. Every declaration here is comptime data or a
//! pure function of it.
const std = @import("std");
const material = @import("../material.zig");

pub const Contact = struct {
    /// Coulomb friction coefficient, dimensionless and >= 0.
    friction: f32 = 0,

    /// Coefficient of restitution, dimensionless in [0, 1]. Zero does not
    /// bounce, 1 rebounds at the approach speed.
    restitution: f32 = 0,
};

fn pairTable(comptime combine: fn (f32, f32) f32, comptime field: []const u8) [material.table.len][material.table.len]f32 {
    var out: [material.table.len][material.table.len]f32 = undefined;
    for (material.table, 0..) |a, i| {
        for (material.table, 0..) |b, j| out[i][j] = combine(@field(a.contact, field), @field(b.contact, field));
    }
    return out;
}

fn geometricMean(a: f32, b: f32) f32 {
    return @sqrt(a * b);
}

fn larger(a: f32, b: f32) f32 {
    return @max(a, b);
}

const friction_pairs = pairTable(geometricMean, "friction");
const restitution_pairs = pairTable(larger, "restitution");

/// Friction coefficient for a contact between two materials.
///
/// Symmetric in its arguments. Out-of-range indices resolve to air, which has
/// zero friction.
pub fn friction(a: u8, b: u8) f32 {
    if (a >= material.table.len or b >= material.table.len) return 0;
    return friction_pairs[a][b];
}

/// Restitution for a contact between two materials.
///
/// Symmetric in its arguments. Out-of-range indices resolve to air, which does
/// not bounce.
pub fn restitution(a: u8, b: u8) f32 {
    if (a >= material.table.len or b >= material.table.len) return 0;
    return restitution_pairs[a][b];
}

test "combining a pair is symmetric and lands between the two materials" {
    const concrete = material.concrete;
    const wood = material.wood;

    try std.testing.expectEqual(friction(concrete, wood), friction(wood, concrete));
    try std.testing.expectEqual(restitution(concrete, wood), restitution(wood, concrete));

    const mixed = friction(concrete, wood);
    try std.testing.expect(mixed > friction(wood, wood));
    try std.testing.expect(mixed < friction(concrete, concrete));

    try std.testing.expectEqual(restitution(wood, wood), restitution(concrete, wood));
}

test "an unknown index behaves as air at a contact" {
    try std.testing.expectEqual(@as(f32, 0), friction(material.concrete, 200));
    try std.testing.expectEqual(@as(f32, 0), restitution(200, material.wood));
}
