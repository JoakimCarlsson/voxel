//! A row-major 3x3 matrix: rotations and inertia tensors.
//!
//! Inverting a singular matrix gives null rather than a NaN.
const std = @import("std");
const Vec3 = @import("vec3.zig").Vec3;
const Quat = @import("quat.zig").Quat;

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

// -- tests -------------------------------------------------------------------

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
