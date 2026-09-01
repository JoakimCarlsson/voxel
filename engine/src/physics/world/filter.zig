//! What a query may hit, how closely it looks, and what it reports back.
//!
//! Every entry point in `query/` takes a `Filter` and answers in `Hit`s or
//! `Overlap`s.
//!
//! # Filtering
//!
//! A body matches when `Body.layer & Filter.mask` is non-zero, its kind is in
//! `Filter.kinds`, and its handle is not `Filter.ignore`.
//!
//! # Precision
//!
//!   .body    reject on the body's world bounding box and stop there. One slab
//!            test per candidate, no grid descent, `query_dda_steps` zero.
//!   .voxel   descend into the body's voxel grid and report the voxel and its
//!            material. The default.
//!
//! Units: metres, world space, right-handed with +Y up. A distance is measured
//! along the query's ray from its origin; a normal is a unit vector pointing out
//! of the surface that was hit.
//!
//! Allocation: none. Errors: none. Thread safety: plain data.
const std = @import("std");
const math = @import("core").math;
const material = @import("voxel").material;
const Body = @import("../body/rigid_body.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// How deeply a query looks into a body.
pub const Precision = enum {
    /// The body's world bounding box, and no grid descent.
    body,
    /// The voxel grid, reporting the voxel coordinate and its material.
    voxel,
};

/// Body kinds a query considers.
pub const Kinds = packed struct {
    static: bool = false,
    dynamic: bool = false,
    kinematic: bool = false,
    sensor: bool = false,

    /// The three kinds that own solid geometry. The default.
    pub const solid: Kinds = .{ .static = true, .dynamic = true, .kinematic = true };
    /// Sensors alone.
    pub const sensors: Kinds = .{ .sensor = true };
    /// Every kind.
    pub const all: Kinds = .{ .static = true, .dynamic = true, .kinematic = true, .sensor = true };

    pub fn has(self: Kinds, kind: Body.Kind) bool {
        return switch (kind) {
            .static => self.static,
            .dynamic => self.dynamic,
            .kinematic => self.kinematic,
            .sensor => self.sensor,
        };
    }
};

/// Which bodies a query may hit, and how closely it looks at them.
pub const Filter = struct {
    /// Matched against `Body.layer`; a body is considered when the two share a
    /// bit. The default matches every layer.
    mask: u32 = ~@as(u32, 0),
    /// A body this query never hits, normally the one that issued it. `.none`
    /// ignores nothing.
    ignore: Body.Id = .none,
    /// Body kinds considered.
    kinds: Kinds = .solid,
    /// How deeply to look into a matching body.
    precision: Precision = .voxel,
};

/// One thing a query found.
pub const Hit = struct {
    /// What was hit. A handle, so it may be held across a `World.step`.
    body: Body.Id,
    /// World-space contact point in metres.
    point: Vec3,
    /// Unit world-space normal, pointing out of the surface that was hit.
    normal: Vec3,
    /// Distance from the query's origin, in metres.
    distance: f32,
    /// Voxel coordinate in `body`'s lattice, or null from a `.body` precision
    /// query.
    voxel: ?IVec3 = null,
    /// Material at `voxel`, or `material.air` when `voxel` is null.
    material: u8 = material.air,
    /// Explicit tail bytes keep the result free of undefined padding.
    _padding: [3]u8 = @splat(0),
};

/// One body inside a volume.
pub const Overlap = struct {
    body: Body.Id,
    /// Solid voxels of `body` inside the volume, from a `.voxel` precision
    /// query. Zero from a `.body` precision query.
    voxels: u32 = 0,
};

/// What a multi-result query wrote, and what did not fit.
pub fn Results(comptime T: type) type {
    return struct {
        /// The prefix of the caller's slice that was written.
        items: []const T,
        /// Results the slice had no room for. Not an error; see AGENTS.md
        /// invariant 4.
        dropped: u32,
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "the default kind set holds the three kinds that own solid geometry" {
    const solid: Kinds = .solid;
    try testing.expect(solid.has(.static));
    try testing.expect(solid.has(.dynamic));
    try testing.expect(solid.has(.kinematic));
    try testing.expect(!solid.has(.sensor));
}

test "a default filter matches every layer and ignores nothing" {
    const filter: Filter = .{};
    try testing.expect(filter.mask & 1 != 0);
    try testing.expect(filter.ignore.isNone());
    try testing.expectEqual(Precision.voxel, filter.precision);
}
