//! Material table.
//!
//! A voxel stores one `u8`: an index into `table`. Index 0 is air and means
//! empty; every other index is solid. Out-of-range indices resolve to air
//! rather than reading past the table, so a corrupt voxel cannot crash a lookup.
//!
//! Indices are persistent data: voxels store them, so entries may be appended
//! but must not be reordered.
//!
//! A contact touches two materials, and `contactFriction` and
//! `contactRestitution` are the rules that combine them. Both read a table
//! built at compile time, so a contact pays a lookup rather than a square root.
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

    /// Coulomb friction coefficient, dimensionless and >= 0. Combined with the
    /// other side of a contact by `contactFriction`; never read directly by the
    /// solver.
    friction: f32,

    /// Coefficient of restitution, dimensionless in [0, 1]. Zero does not
    /// bounce, 1 rebounds at the approach speed. Combined by
    /// `contactRestitution`.
    restitution: f32,

    /// Smallest component of this material that `World.collapse` will turn into
    /// a body, in voxels. Smaller components become dust. Lowering it raises
    /// body count sharply, and small bodies are the ones that struggle to sleep.
    min_fragment_voxels: u32,
};

/// Empty space. Always index 0; `Chunk` and `Grid` treat it as "no voxel".
pub const air: u8 = 0;
pub const concrete: u8 = 1;
pub const wood: u8 = 2;

pub const table = [_]Material{
    .{ .name = "air", .density = 0, .strength = 0, .friction = 0, .restitution = 0, .min_fragment_voxels = 0 },
    .{ .name = "concrete", .density = 2400, .strength = 400, .friction = 0.7, .restitution = 0.0, .min_fragment_voxels = 4 },
    .{ .name = "wood", .density = 500, .strength = 120, .friction = 0.45, .restitution = 0.15, .min_fragment_voxels = 2 },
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

/// Dust threshold for a voxel index, in voxels. Air and unknown indices give 0.
pub fn minFragmentVoxels(index: u8) u32 {
    return get(index).min_fragment_voxels;
}

/// Largest dust threshold in the table, in voxels.
///
/// A component with more voxels than this survives whatever it is made of, so
/// `World.collapse` can skip inspecting its materials.
pub const max_min_fragment_voxels: u32 = blk: {
    var most: u32 = 0;
    for (table) |m| most = @max(most, m.min_fragment_voxels);
    break :blk most;
};

fn pairTable(comptime combine: fn (f32, f32) f32, comptime field: []const u8) [table.len][table.len]f32 {
    var out: [table.len][table.len]f32 = undefined;
    for (table, 0..) |a, i| {
        for (table, 0..) |b, j| out[i][j] = combine(@field(a, field), @field(b, field));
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

/// Friction coefficient for a contact between two materials: the geometric mean
/// of the two, so a slippery surface drags a grippy one down towards it.
///
/// Symmetric in its arguments. Out-of-range indices resolve to air, which has
/// zero friction.
pub fn contactFriction(a: u8, b: u8) f32 {
    if (a >= table.len or b >= table.len) return 0;
    return friction_pairs[a][b];
}

/// Restitution for a contact between two materials: the larger of the two, so
/// the bouncier surface wins.
///
/// Symmetric in its arguments. Out-of-range indices resolve to air, which does
/// not bounce.
pub fn contactRestitution(a: u8, b: u8) f32 {
    if (a >= table.len or b >= table.len) return 0;
    return restitution_pairs[a][b];
}

test "air is index zero and massless" {
    try std.testing.expectEqual(@as(u8, 0), air);
    try std.testing.expectEqual(@as(f32, 0), density(air));
    try std.testing.expectEqual(@as(f32, 0), density(200));
}

test "solid materials have mass and strength" {
    try std.testing.expect(density(concrete) > 0);
    try std.testing.expect(strength(concrete) > strength(wood));
}

test "combining a pair is symmetric and lands between the two materials" {
    try std.testing.expectEqual(contactFriction(concrete, wood), contactFriction(wood, concrete));
    try std.testing.expectEqual(contactRestitution(concrete, wood), contactRestitution(wood, concrete));

    const mixed = contactFriction(concrete, wood);
    try std.testing.expect(mixed > contactFriction(wood, wood));
    try std.testing.expect(mixed < contactFriction(concrete, concrete));

    try std.testing.expectEqual(
        contactRestitution(wood, wood),
        contactRestitution(concrete, wood),
    );
}

test "an unknown index behaves as air at a contact" {
    try std.testing.expectEqual(@as(f32, 0), contactFriction(concrete, 200));
    try std.testing.expectEqual(@as(f32, 0), contactRestitution(200, wood));
    try std.testing.expectEqual(@as(u32, 0), minFragmentVoxels(200));
}
