//! The sleep pass, run once at the end of a frame.
//!
//! A dynamic body that has stayed put for long enough stops being integrated and
//! stops generating contacts. The per-body rule and its timer are
//! `Body.updateSleep`, which measures displacement rather than velocity; this
//! pass applies it to every dynamic body and counts the outcome.
//!
//! It walks the whole registry rather than one island, so it stays on the
//! calling thread even when the solve fans out.
//!
//! Units: seconds. Allocation: none. Errors: none. Thread safety: none.
const std = @import("std");
const solver = @import("../solver/solver.zig");
const Body = @import("../body/rigid_body.zig");

/// Update every dynamic body's sleep state and count the outcome into `stats`.
pub fn update(bodies: *Body.Map, dt: f32, stats: *solver.Stats) void {
    var it = bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind != .dynamic) continue;
        if (body.updateSleep(dt)) stats.asleep += 1 else stats.awake += 1;
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const config = @import("core").constants;
const material = @import("voxel").material;
const math = @import("core").math;
const Chunk = @import("voxel").Chunk;

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,

    fn deinit(self: *Fixture) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(testing.allocator);
        self.bodies.deinit(testing.allocator);
        self.pool.deinit(testing.allocator);
    }

    fn add(self: *Fixture, kind: Body.Kind) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try body.fillBox(testing.allocator, IVec3.zero, IVec3.zero, material.concrete);
        try body.refresh(testing.allocator);
        return try self.bodies.add(testing.allocator, body);
    }
};

test "only dynamic bodies are counted, and every one lands in exactly one column" {
    var f: Fixture = .{};
    defer f.deinit();

    _ = try f.add(.dynamic);
    _ = try f.add(.dynamic);
    _ = try f.add(.static);
    _ = try f.add(.kinematic);
    _ = try f.add(.sensor);

    var stats: solver.Stats = .{};
    update(&f.bodies, config.dt, &stats);
    try testing.expectEqual(@as(u32, 2), stats.awake + stats.asleep);
}

test "a still body sleeps after enough frames and a moving one does not" {
    var f: Fixture = .{};
    defer f.deinit();

    const still = try f.add(.dynamic);
    const moving = try f.add(.dynamic);

    var stats: solver.Stats = .{};
    for (0..600) |_| {
        f.bodies.get(moving).?.pos.y -= 0.01;
        f.bodies.get(moving).?.vel = Vec3.init(0, -0.6, 0);
        stats = .{};
        update(&f.bodies, config.dt, &stats);
    }

    try testing.expect(f.bodies.get(still).?.asleep);
    try testing.expect(!f.bodies.get(moving).?.asleep);
    try testing.expectEqual(@as(u32, 1), stats.asleep);
    try testing.expectEqual(@as(u32, 1), stats.awake);
}
