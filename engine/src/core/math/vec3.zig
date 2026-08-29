//! A single-precision 3-vector: positions, directions and extents in metres.
//!
//! `extern struct`, so the layout is guaranteed where one is written to a file
//! or handed to a GPU. Normalising a zero vector gives zero rather than a NaN.
const std = @import("std");
const IVec3 = @import("ivec3.zig").IVec3;

pub const Vec3 = extern struct {
    x: f32 = 0,
    y: f32 = 0,
    z: f32 = 0,

    pub const zero: Vec3 = .{};

    pub fn init(x: f32, y: f32, z: f32) Vec3 {
        return .{ .x = x, .y = y, .z = z };
    }
    pub fn splat(s: f32) Vec3 {
        return .{ .x = s, .y = s, .z = s };
    }
    pub fn add(a: Vec3, b: Vec3) Vec3 {
        return .{ .x = a.x + b.x, .y = a.y + b.y, .z = a.z + b.z };
    }
    pub fn sub(a: Vec3, b: Vec3) Vec3 {
        return .{ .x = a.x - b.x, .y = a.y - b.y, .z = a.z - b.z };
    }
    pub fn mul(a: Vec3, b: Vec3) Vec3 {
        return .{ .x = a.x * b.x, .y = a.y * b.y, .z = a.z * b.z };
    }
    pub fn scale(a: Vec3, s: f32) Vec3 {
        return .{ .x = a.x * s, .y = a.y * s, .z = a.z * s };
    }
    pub fn neg(a: Vec3) Vec3 {
        return .{ .x = -a.x, .y = -a.y, .z = -a.z };
    }
    pub fn dot(a: Vec3, b: Vec3) f32 {
        return a.x * b.x + a.y * b.y + a.z * b.z;
    }
    pub fn cross(a: Vec3, b: Vec3) Vec3 {
        return .{
            .x = a.y * b.z - a.z * b.y,
            .y = a.z * b.x - a.x * b.z,
            .z = a.x * b.y - a.y * b.x,
        };
    }
    pub fn lenSq(a: Vec3) f32 {
        return dot(a, a);
    }
    pub fn len(a: Vec3) f32 {
        return @sqrt(dot(a, a));
    }
    /// Unit vector along `a`, or zero when `a` is too short to have a
    /// direction. Never returns NaN.
    pub fn normalize(a: Vec3) Vec3 {
        const l = a.len();
        return if (l > 1e-20) a.scale(1.0 / l) else Vec3.zero;
    }
    /// Component-wise floor, towards negative infinity: -0.5 becomes -1, not 0,
    /// so a position maps to the voxel containing it on both sides of the
    /// origin.
    pub fn floorToI(a: Vec3) IVec3 {
        return .{
            .x = @intFromFloat(@floor(a.x)),
            .y = @intFromFloat(@floor(a.y)),
            .z = @intFromFloat(@floor(a.z)),
        };
    }
    pub fn eqlApprox(a: Vec3, b: Vec3, eps: f32) bool {
        return @abs(a.x - b.x) <= eps and @abs(a.y - b.y) <= eps and @abs(a.z - b.z) <= eps;
    }
};

// -- tests -------------------------------------------------------------------

test "vec3 basics" {
    const a = Vec3.init(1, 2, 3);
    const b = Vec3.init(4, 5, 6);
    try std.testing.expectEqual(@as(f32, 32), a.dot(b));
    try std.testing.expect(a.cross(b).eqlApprox(Vec3.init(-3, 6, -3), 1e-6));
    try std.testing.expectEqual(@as(f32, 5), Vec3.init(3, 4, 0).len());
}

test "vec3 floor handles negatives" {
    const v = Vec3.init(-0.5, 0.5, -1.5).floorToI();
    try std.testing.expect(v.eql(IVec3.init(-1, 0, -2)));
}
