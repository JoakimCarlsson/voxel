//! A unit quaternion orientation.
//!
//! Expected to be unit length; the operations that can denormalise it
//! renormalise as they go. Angles are radians and rotation is right-handed.
const std = @import("std");
const Vec3 = @import("vec3.zig").Vec3;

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

    /// Absolute angle between two orientations, in radians, in [0, pi].
    ///
    /// A quaternion and its negation describe the same orientation, so this uses
    /// the absolute dot product and never reports more than half a turn.
    pub fn angleTo(a: Quat, b: Quat) f32 {
        const d = @abs(a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w);
        return 2.0 * std.math.acos(@min(d, 1.0));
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

// -- tests -------------------------------------------------------------------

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
