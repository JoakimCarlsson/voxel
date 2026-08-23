//! Vector, quaternion and matrix types.
//!
//! Only what the engine needs: positions, directions, orientations and inertia
//! tensors. Single precision throughout.
//!
//! Conventions: right-handed, +Y up, angles in radians. `Quat` is expected to be
//! unit length, and the operations that can denormalise it renormalise as they
//! go. `Mat3` is row-major.
//!
//! `Vec3` and `IVec3` are `extern struct` so their layout is guaranteed, which
//! matters where they are written to files or handed to a GPU.
//!
//! Degenerate inputs return a defined result rather than a NaN: normalising a
//! zero vector gives zero, and inverting a singular matrix gives null.
const std = @import("std");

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
    /// Component-wise floor, towards negative infinity: -0.5 becomes -1, not 0.
    ///
    /// This is what makes a world position map to the voxel containing it on
    /// both sides of the origin.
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

pub const IVec3 = extern struct {
    x: i32 = 0,
    y: i32 = 0,
    z: i32 = 0,

    pub const zero: IVec3 = .{};

    pub fn init(x: i32, y: i32, z: i32) IVec3 {
        return .{ .x = x, .y = y, .z = z };
    }
    pub fn add(a: IVec3, b: IVec3) IVec3 {
        return .{ .x = a.x + b.x, .y = a.y + b.y, .z = a.z + b.z };
    }
    pub fn sub(a: IVec3, b: IVec3) IVec3 {
        return .{ .x = a.x - b.x, .y = a.y - b.y, .z = a.z - b.z };
    }
    pub fn eql(a: IVec3, b: IVec3) bool {
        return a.x == b.x and a.y == b.y and a.z == b.z;
    }
    pub fn toVec3(a: IVec3) Vec3 {
        return .{
            .x = @floatFromInt(a.x),
            .y = @floatFromInt(a.y),
            .z = @floatFromInt(a.z),
        };
    }
    pub fn min(a: IVec3, b: IVec3) IVec3 {
        return .{ .x = @min(a.x, b.x), .y = @min(a.y, b.y), .z = @min(a.z, b.z) };
    }
    pub fn max(a: IVec3, b: IVec3) IVec3 {
        return .{ .x = @max(a.x, b.x), .y = @max(a.y, b.y), .z = @max(a.z, b.z) };
    }
};

/// Unit quaternion. Orientation only; no scale anywhere in this engine.
pub const Quat = extern struct {
    x: f32 = 0,
    y: f32 = 0,
    z: f32 = 0,
    w: f32 = 1,

    pub const identity: Quat = .{};

    pub fn fromAxisAngle(axis: Vec3, angle: f32) Quat {
        const n = axis.normalize();
        const h = angle * 0.5;
        const s = @sin(h);
        return .{ .x = n.x * s, .y = n.y * s, .z = n.z * s, .w = @cos(h) };
    }

    pub fn mul(a: Quat, b: Quat) Quat {
        return .{
            .x = a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            .y = a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
            .z = a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
            .w = a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        };
    }

    pub fn conjugate(q: Quat) Quat {
        return .{ .x = -q.x, .y = -q.y, .z = -q.z, .w = q.w };
    }

    /// Unit quaternion along `q`, or `identity` when `q` is too small to have
    /// a direction. Never returns NaN.
    pub fn normalize(q: Quat) Quat {
        const l2 = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
        if (l2 < 1e-20) return .identity;
        const inv = 1.0 / @sqrt(l2);
        return .{ .x = q.x * inv, .y = q.y * inv, .z = q.z * inv, .w = q.w * inv };
    }

    /// Rotate a vector by this quaternion.
    pub fn rotate(q: Quat, v: Vec3) Vec3 {
        const u = Vec3.init(q.x, q.y, q.z);
        const t = u.cross(v).scale(2.0);
        return v.add(t.scale(q.w)).add(u.cross(t));
    }

    pub fn rotateInv(q: Quat, v: Vec3) Vec3 {
        return q.conjugate().rotate(v);
    }

    /// Integrate orientation by angular velocity over dt, then renormalize.
    pub fn integrate(q: Quat, omega: Vec3, dt: f32) Quat {
        const dq = Quat{
            .x = omega.x * dt * 0.5,
            .y = omega.y * dt * 0.5,
            .z = omega.z * dt * 0.5,
            .w = 0,
        };
        const spin = dq.mul(q);
        const next: Quat = .{
            .x = q.x + spin.x,
            .y = q.y + spin.y,
            .z = q.z + spin.z,
            .w = q.w + spin.w,
        };
        return next.normalize();
    }
};

/// Row-major 3x3 matrix. Exists for one reason: the inertia tensor of a voxel
/// body is not diagonal, and pretending it is makes tumbling debris look wrong.
pub const Mat3 = extern struct {
    m: [9]f32,

    pub const zero: Mat3 = .{ .m = @splat(0) };
    pub const identity: Mat3 = .{ .m = .{ 1, 0, 0, 0, 1, 0, 0, 0, 1 } };

    pub fn at(a: Mat3, row: usize, col: usize) f32 {
        return a.m[row * 3 + col];
    }

    pub fn diagonal(d: Vec3) Mat3 {
        return .{ .m = .{ d.x, 0, 0, 0, d.y, 0, 0, 0, d.z } };
    }

    pub fn add(a: Mat3, b: Mat3) Mat3 {
        var r: Mat3 = .zero;
        for (0..9) |i| r.m[i] = a.m[i] + b.m[i];
        return r;
    }

    pub fn scale(a: Mat3, s: f32) Mat3 {
        var r: Mat3 = .zero;
        for (0..9) |i| r.m[i] = a.m[i] * s;
        return r;
    }

    pub fn mul(a: Mat3, b: Mat3) Mat3 {
        var r: Mat3 = .zero;
        for (0..3) |i| {
            for (0..3) |j| {
                var s: f32 = 0;
                for (0..3) |k| s += a.at(i, k) * b.at(k, j);
                r.m[i * 3 + j] = s;
            }
        }
        return r;
    }

    pub fn transpose(a: Mat3) Mat3 {
        var r: Mat3 = .zero;
        for (0..3) |i| {
            for (0..3) |j| r.m[i * 3 + j] = a.at(j, i);
        }
        return r;
    }

    pub fn mulVec(a: Mat3, v: Vec3) Vec3 {
        return .{
            .x = a.m[0] * v.x + a.m[1] * v.y + a.m[2] * v.z,
            .y = a.m[3] * v.x + a.m[4] * v.y + a.m[5] * v.z,
            .z = a.m[6] * v.x + a.m[7] * v.y + a.m[8] * v.z,
        };
    }

    pub fn determinant(a: Mat3) f32 {
        return a.m[0] * (a.m[4] * a.m[8] - a.m[5] * a.m[7]) -
            a.m[1] * (a.m[3] * a.m[8] - a.m[5] * a.m[6]) +
            a.m[2] * (a.m[3] * a.m[7] - a.m[4] * a.m[6]);
    }

    /// Inverse, or null when singular. A body of fewer than three
    /// non-collinear voxels has a singular inertia tensor, which is exactly the
    /// degenerate case that has to be handled rather than crashed on.
    pub fn inverse(a: Mat3) ?Mat3 {
        const det = a.determinant();
        if (@abs(det) < 1e-20) return null;
        const inv_det = 1.0 / det;
        var r: Mat3 = .zero;
        r.m[0] = (a.m[4] * a.m[8] - a.m[5] * a.m[7]) * inv_det;
        r.m[1] = (a.m[2] * a.m[7] - a.m[1] * a.m[8]) * inv_det;
        r.m[2] = (a.m[1] * a.m[5] - a.m[2] * a.m[4]) * inv_det;
        r.m[3] = (a.m[5] * a.m[6] - a.m[3] * a.m[8]) * inv_det;
        r.m[4] = (a.m[0] * a.m[8] - a.m[2] * a.m[6]) * inv_det;
        r.m[5] = (a.m[2] * a.m[3] - a.m[0] * a.m[5]) * inv_det;
        r.m[6] = (a.m[3] * a.m[7] - a.m[4] * a.m[6]) * inv_det;
        r.m[7] = (a.m[1] * a.m[6] - a.m[0] * a.m[7]) * inv_det;
        r.m[8] = (a.m[0] * a.m[4] - a.m[1] * a.m[3]) * inv_det;
        return r;
    }

    pub fn fromQuat(q: Quat) Mat3 {
        const xx = q.x * q.x;
        const yy = q.y * q.y;
        const zz = q.z * q.z;
        const xy = q.x * q.y;
        const xz = q.x * q.z;
        const yz = q.y * q.z;
        const wx = q.w * q.x;
        const wy = q.w * q.y;
        const wz = q.w * q.z;
        return .{ .m = .{
            1 - 2 * (yy + zz), 2 * (xy - wz),     2 * (xz + wy),
            2 * (xy + wz),     1 - 2 * (xx + zz), 2 * (yz - wx),
            2 * (xz - wy),     2 * (yz + wx),     1 - 2 * (xx + yy),
        } };
    }
};

/// Rigid transform: rotate then translate. Used to move between a body's
/// local voxel space and world space.
pub const Transform = extern struct {
    pos: Vec3 = .zero,
    rot: Quat = .identity,

    pub const identity: Transform = .{};

    pub fn toWorld(t: Transform, local: Vec3) Vec3 {
        return t.rot.rotate(local).add(t.pos);
    }
    pub fn toLocal(t: Transform, world: Vec3) Vec3 {
        return t.rot.rotateInv(world.sub(t.pos));
    }
};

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

test "quat rotate is length preserving and composes" {
    const q = Quat.fromAxisAngle(Vec3.init(0, 1, 0), std.math.pi * 0.5);
    const v = q.rotate(Vec3.init(1, 0, 0));
    try std.testing.expect(v.eqlApprox(Vec3.init(0, 0, -1), 1e-5));
    try std.testing.expect(q.rotateInv(v).eqlApprox(Vec3.init(1, 0, 0), 1e-5));
}

test "quat integrate stays normalized" {
    var q = Quat.identity;
    var i: usize = 0;
    while (i < 1000) : (i += 1) {
        q = q.integrate(Vec3.init(3, -2, 7), 1.0 / 60.0);
    }
    const l = @sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w);
    try std.testing.expectApproxEqAbs(@as(f32, 1.0), l, 1e-4);
}

test "transform round trip" {
    const t = Transform{
        .pos = Vec3.init(10, -3, 2),
        .rot = Quat.fromAxisAngle(Vec3.init(1, 1, 0), 0.7),
    };
    const p = Vec3.init(1, 2, 3);
    try std.testing.expect(t.toLocal(t.toWorld(p)).eqlApprox(p, 1e-4));
}

test "mat3 inverse round trips" {
    const a = Mat3{ .m = .{ 4, 1, 2, 1, 5, 3, 2, 3, 6 } };
    const inv = a.inverse().?;
    const id = a.mul(inv);
    for (0..3) |i| {
        for (0..3) |j| {
            const expected: f32 = if (i == j) 1 else 0;
            try std.testing.expectApproxEqAbs(expected, id.at(i, j), 1e-4);
        }
    }
}

test "mat3 with two identical rows has no inverse" {
    const a = Mat3{ .m = .{ 1, 2, 3, 1, 2, 3, 4, 5, 6 } };
    try std.testing.expect(a.inverse() == null);
}

test "mat3 from quat agrees with quat rotate" {
    const q = Quat.fromAxisAngle(Vec3.init(0.3, -0.7, 0.5), 1.1);
    const m = Mat3.fromQuat(q);
    const v = Vec3.init(2, -3, 1.5);
    try std.testing.expect(m.mulVec(v).eqlApprox(q.rotate(v), 1e-4));
}
