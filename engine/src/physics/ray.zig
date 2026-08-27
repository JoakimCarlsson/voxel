//! A ray in world space, and the box geometry every traversal above it needs.
//!
//! Units: metres, world space unless a caller supplies lattice coordinates, in
//! which case the same functions answer in lattice units. A distance is
//! measured along the ray in multiples of `Ray.dir`'s length.
//!
//! Allocation: none. Errors: none. Thread safety: pure functions, so any.
const std = @import("std");
const math = @import("../core/math.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// A ray in world space.
pub const Ray = struct {
    /// Start point in world metres.
    origin: Vec3,
    /// Direction. Distances are reported in multiples of its length, so pass a
    /// unit vector to get metres.
    dir: Vec3,
    /// Longest distance considered, in metres.
    max_distance: f32 = std.math.floatMax(f32),
};

/// The interval of a ray inside a box, and the axis it entered through.
pub const Span = struct {
    t0: f32,
    t1: f32,
    axis: u2,
};

/// `1/x`, or infinity when `x` is zero.
pub fn invOf(x: f32) f32 {
    return if (x != 0) 1.0 / x else std.math.inf(f32);
}

/// Per-axis sign of `d`, zero where the component is zero.
pub fn stepOf(d: Vec3) IVec3 {
    return IVec3.init(
        if (d.x > 0) 1 else if (d.x < 0) @as(i32, -1) else 0,
        if (d.y > 0) 1 else if (d.y < 0) @as(i32, -1) else 0,
        if (d.z > 0) 1 else if (d.z < 0) @as(i32, -1) else 0,
    );
}

/// Axis `d` points along most strongly.
pub fn dominantAxis(d: Vec3) u2 {
    const a = Vec3.init(@abs(d.x), @abs(d.y), @abs(d.z));
    if (a.x >= a.y and a.x >= a.z) return 0;
    return if (a.y >= a.z) 1 else 2;
}

/// Outward unit normal of the face crossed on `axis` while stepping `step`.
pub fn faceNormal(axis: u2, step: IVec3) Vec3 {
    return switch (axis) {
        0 => Vec3.init(if (step.x > 0) -1 else 1, 0, 0),
        1 => Vec3.init(0, if (step.y > 0) -1 else 1, 0),
        else => Vec3.init(0, 0, if (step.z > 0) -1 else 1),
    };
}

/// The interval of the ray `o + d * t` inside the box `[lo, hi]`, or null when
/// it misses. A zero direction component is decided by containment, so a ray
/// running along a face plane is handled.
pub fn slab(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) ?Span {
    var t0: f32 = -std.math.floatMax(f32);
    var t1: f32 = std.math.floatMax(f32);
    var axis: u2 = 0;

    inline for (.{ 0, 1, 2 }) |i| {
        const oi = component(o, i);
        const di = component(d, i);
        const loi = component(lo, i);
        const hii = component(hi, i);
        if (di == 0) {
            if (oi < loi or oi > hii) return null;
        } else {
            const inv = 1.0 / di;
            const a = (loi - oi) * inv;
            const b = (hii - oi) * inv;
            const near = @min(a, b);
            const far = @max(a, b);
            if (near > t0) {
                t0 = near;
                axis = i;
            }
            t1 = @min(t1, far);
        }
    }
    if (t1 < @max(t0, 0)) return null;
    return .{ .t0 = t0, .t1 = t1, .axis = axis };
}

pub fn component(v: Vec3, comptime i: usize) f32 {
    return switch (i) {
        0 => v.x,
        1 => v.y,
        else => v.z,
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a slab test reports the interval inside the box and the axis entered" {
    const span = slab(
        Vec3.init(-5, 0, 0),
        Vec3.init(1, 0, 0),
        Vec3.splat(-1),
        Vec3.splat(1),
    ).?;
    try testing.expectApproxEqAbs(@as(f32, 4), span.t0, 1e-6);
    try testing.expectApproxEqAbs(@as(f32, 6), span.t1, 1e-6);
    try testing.expectEqual(@as(u2, 0), span.axis);
}

test "a ray running along a face plane is decided by containment" {
    try testing.expect(slab(
        Vec3.init(-5, 1, 0),
        Vec3.init(1, 0, 0),
        Vec3.splat(-1),
        Vec3.splat(1),
    ) != null);
    try testing.expect(slab(
        Vec3.init(-5, 2, 0),
        Vec3.init(1, 0, 0),
        Vec3.splat(-1),
        Vec3.splat(1),
    ) == null);
}

test "a face normal opposes the step that crossed it" {
    const step = stepOf(Vec3.init(1, -1, 0));
    try testing.expect(faceNormal(0, step).eqlApprox(Vec3.init(-1, 0, 0), 1e-6));
    try testing.expect(faceNormal(1, step).eqlApprox(Vec3.init(0, 1, 0), 1e-6));
    try testing.expect(faceNormal(2, step).eqlApprox(Vec3.init(0, 0, 1), 1e-6));
}

test "the dominant axis is the one the direction points along most strongly" {
    try testing.expectEqual(@as(u2, 0), dominantAxis(Vec3.init(-3, 1, 2)));
    try testing.expectEqual(@as(u2, 1), dominantAxis(Vec3.init(1, 3, 2)));
    try testing.expectEqual(@as(u2, 2), dominantAxis(Vec3.init(1, 2, 3)));
}
