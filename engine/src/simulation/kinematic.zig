//! The kinematic phase: advancing code-driven bodies from their own velocities.
//!
//! A `.kinematic` body is moved by whoever set its `vel` and `omega`: gravity
//! does not reach it and the solver never writes to it. This phase turns those
//! velocities into a pose.
//!
//! It runs first in the frame, so every later phase sees this frame's pose; see
//! AGENTS.md invariant 7.
//!
//! # What it disturbs
//!
//! A kinematic body that moved wakes whatever was resting where it now is,
//! through `World.disturbOverlapping`. It does not mark itself dirty: only its
//! transform moved.
//!
//! Units: metres, seconds, radians. Allocation: none. Errors: none.
//!
//! Complexity: O(slots), plus O(slots) per kinematic body that moved.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const config = @import("core").constants;
const World = @import("world.zig");

/// Advance every kinematic body by `dt` seconds of its own `vel` and `omega`,
/// and disturb anything resting where it now is.
pub fn integrate(world: *World, dt: f32) void {
    var it = world.bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind != .kinematic) continue;
        if (body.vel.eqlApprox(.zero, 0) and body.omega.eqlApprox(.zero, 0)) continue;
        body.pos = body.pos.add(body.vel.scale(dt));
        body.rot = body.rot.integrate(body.omega, dt);
        const box = body.worldAabb() orelse continue;
        world.disturbOverlapping(box.expand(config.voxel_size), e.id);
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("core").math;
const Body = @import("../physics/body/rigid_body.zig");

const Vec3 = math.Vec3;

test "a kinematic body moves from its own velocity and gravity never touches it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddCube(&w, .kinematic, Vec3.init(0, 5, 0));
    w.get(id).?.vel = Vec3.init(1, 0, 0);

    for (0..60) |_| _ = try w.step();

    const body = w.get(id).?;
    try testing.expectApproxEqAbs(@as(f32, 1.0), body.pos.x, 1e-3);
    try testing.expectApproxEqAbs(@as(f32, 5.0), body.pos.y, 1e-6);
    try testing.expectApproxEqAbs(@as(f32, 1.0), body.vel.x, 0);
    try testing.expectEqual(@as(f32, 0), body.inv_mass);
    try testing.expectEqual(Body.Kind.kinematic, body.kind);
}

test "a dynamic body resting on a kinematic one does not push it down" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const platform = try World.testAddCube(&w, .kinematic, Vec3.init(0, 2, 0));
    const rider = try World.testAddCube(&w, .dynamic, Vec3.init(0, 2.4, 0));

    for (0..120) |_| _ = try w.step();

    try testing.expectApproxEqAbs(@as(f32, 2.0), w.get(platform).?.pos.y, 1e-6);
    try testing.expect(w.get(rider).?.pos.y > 2.0);
}
