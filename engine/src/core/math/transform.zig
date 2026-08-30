//! A rigid transform: a position and an orientation.
const std = @import("std");
const Vec3 = @import("vec3.zig").Vec3;
const Quat = @import("quat.zig").Quat;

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

// -- tests -------------------------------------------------------------------

test "transform round trip" {
    const t = Transform{
        .pos = Vec3.init(10, -3, 2),
        .rot = Quat.fromAxisAngle(Vec3.init(1, 1, 0), 0.7),
    };
    const p = Vec3.init(1, 2, 3);
    try std.testing.expect(t.toLocal(t.toWorld(p)).eqlApprox(p, 1e-4));
}
