//! Integration of velocity and of transform, once per substep.
//!
//! Gravity is applied here, not by the caller. `velocities` runs at the top of
//! each substep and `positions` at the bottom, so the contact solve in between
//! sees this substep's velocities and the next one sees this substep's poses.
//!
//! Only awake dynamic bodies move; a static, kinematic or sleeping body is
//! skipped.
//!
//! Units: metres, seconds. Allocation: none. Errors: none.
//!
//! Thread safety: writes the bodies of the island it is given, and no island
//! shares a dynamic body with another.
const std = @import("std");
const config = @import("../../core/config.zig");
const Body = @import("../../voxel/Body.zig");

/// Apply gravity to each awake body of `members` for a substep of `h` seconds.
pub fn velocities(bodies: *Body.Map, members: []const Body.Id, h: f32) void {
    for (members) |id| {
        const body = bodies.get(id) orelse continue;
        if (body.kind != .dynamic or body.asleep) continue;
        body.vel.y += config.gravity * h;
    }
}

/// Advance the transform of each awake body of `members` by `h` seconds.
///
/// Orientation is integrated from angular velocity and renormalised, so
/// repeated substeps cannot accumulate a non-unit quaternion.
pub fn positions(bodies: *Body.Map, members: []const Body.Id, h: f32) void {
    for (members) |id| {
        const body = bodies.get(id) orelse continue;
        if (body.kind != .dynamic or body.asleep) continue;
        body.pos = body.pos.add(body.vel.scale(h));
        body.rot = body.rot.integrate(body.omega, h);
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("../../voxel/material.zig");
const math = @import("../../core/math.zig");
const edit = @import("../../voxel/edit.zig");
const Chunk = @import("../../voxel/Chunk.zig");

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

/// A registry of one body per kind given, and the handles in the same order.
const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    members: [4]Body.Id = undefined,
    count: usize = 0,

    fn deinit(self: *Fixture) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(testing.allocator);
        self.bodies.deinit(testing.allocator);
        self.pool.deinit(testing.allocator);
    }

    fn add(self: *Fixture, kind: Body.Kind) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try edit.fillBox(testing.allocator, &body, IVec3.zero, IVec3.zero, material.concrete);
        try body.refresh(testing.allocator);
        const id = try self.bodies.add(testing.allocator, body);
        self.members[self.count] = id;
        self.count += 1;
        return id;
    }

    fn held(self: *Fixture) []const Body.Id {
        return self.members[0..self.count];
    }
};

test "gravity reaches an awake dynamic body and nothing else" {
    var f: Fixture = .{};
    defer f.deinit();

    const awake = try f.add(.dynamic);
    const asleep = try f.add(.dynamic);
    const static = try f.add(.static);
    const kinematic = try f.add(.kinematic);
    f.bodies.get(asleep).?.asleep = true;

    velocities(&f.bodies, f.held(), config.dt);

    try testing.expectApproxEqAbs(config.gravity * config.dt, f.bodies.get(awake).?.vel.y, 1e-6);
    try testing.expectEqual(@as(f32, 0), f.bodies.get(asleep).?.vel.y);
    try testing.expectEqual(@as(f32, 0), f.bodies.get(static).?.vel.y);
    try testing.expectEqual(@as(f32, 0), f.bodies.get(kinematic).?.vel.y);
}

test "a transform advances by velocity times the substep" {
    var f: Fixture = .{};
    defer f.deinit();

    const id = try f.add(.dynamic);
    const start = f.bodies.get(id).?.pos;
    f.bodies.get(id).?.vel = Vec3.init(2, -3, 0.5);

    positions(&f.bodies, f.held(), 0.5);
    const moved = f.bodies.get(id).?.pos.sub(start);
    try testing.expect(moved.eqlApprox(Vec3.init(1, -1.5, 0.25), 1e-6));
}

test "repeated substeps leave the orientation a unit quaternion" {
    var f: Fixture = .{};
    defer f.deinit();

    const id = try f.add(.dynamic);
    f.bodies.get(id).?.omega = Vec3.init(7, -4, 11);

    for (0..1000) |_| positions(&f.bodies, f.held(), config.dt);

    const rot = f.bodies.get(id).?.rot;
    const len = @sqrt(rot.x * rot.x + rot.y * rot.y + rot.z * rot.z + rot.w * rot.w);
    try testing.expectApproxEqAbs(@as(f32, 1), len, 1e-5);
}

test "a stale handle is skipped rather than followed" {
    var f: Fixture = .{};
    defer f.deinit();

    const id = try f.add(.dynamic);
    var removed = f.bodies.remove(testing.allocator, id).?;
    removed.deinit(testing.allocator);

    velocities(&f.bodies, f.held(), config.dt);
    positions(&f.bodies, f.held(), config.dt);
    try testing.expect(f.bodies.get(id) == null);
}
