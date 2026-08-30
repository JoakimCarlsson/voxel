//! How far a material can carry itself away from whatever holds it up.
//!
//! Connectivity is topological: a voxel is attached if it shares a face with an
//! attached voxel, whatever either is made of. That alone would let one thread of
//! cloth hold up a concrete wall. `span` is the material's answer to "and for how
//! far": a voxel of a limited material must sit within `span` steps of something
//! that can hold itself, or it comes away as debris.
//!
//! This is not a stress model. Nothing here knows what a structure weighs, and a
//! long span carries as much as a short one. It is the cheapest rule that makes
//! foliage behave unlike stone, and it costs one pass over a body's voxels; see
//! `destruction/cohesion.zig` and `docs/architecture.md`.
//!
//! Thread safety: none needed. Every declaration here is comptime data or a pure
//! function of it.
const std = @import("std");
const material = @import("../material.zig");

pub const Cohesion = struct {
    /// Steps this material may reach from its support before it tears, in
    /// voxels. Zero, the default, is unlimited: the material holds wherever it
    /// is attached, which is how every material behaved before this existed.
    ///
    /// Read by `destruction/cohesion.zig`. Lowering it makes a material shed in
    /// larger sheets and, below the scale of the geometry built from it, makes
    /// that geometry fall apart on the first relabel.
    span: u32 = 0,
};

/// Value standing for a span that is never exhausted.
pub const unlimited: u32 = std.math.maxInt(u32);

/// Span for a voxel index, in voxels, or `unlimited`.
///
/// Air and unknown indices report `unlimited`, so a lookup that misses never
/// sheds anything.
pub fn span(index: u8) u32 {
    const s = material.get(index).cohesion.span;
    return if (s == 0) unlimited else s;
}

/// Largest finite span in the table, in voxels. Zero when nothing is limited.
///
/// Bounds the number of rounds the support pass needs.
pub const max_span: u32 = blk: {
    var most: u32 = 0;
    for (material.table) |m| most = @max(most, m.cohesion.span);
    break :blk most;
};

/// Whether any material limits its span at all.
///
/// False makes the whole support pass a no-op, so the cost of this feature is
/// zero for a material table that does not use it.
pub const any_limited: bool = max_span > 0;

test "an unset span is unlimited and a set one is itself" {
    try std.testing.expectEqual(unlimited, span(material.air));
    try std.testing.expectEqual(unlimited, span(200));
    try std.testing.expectEqual(unlimited, span(material.stone));
    try std.testing.expectEqual(unlimited, span(material.steel));
    try std.testing.expect(span(material.leaves) < unlimited);
    try std.testing.expect(span(material.sand) < span(material.leaves));
}

test "the maximum span covers every material" {
    try std.testing.expect(any_limited);
    for (material.table) |m| {
        try std.testing.expect(m.cohesion.span <= max_span);
    }
}
