//! The sensor phase: listing what overlaps each `.sensor` body.
//!
//! A sensor has voxels and a pose but takes no part in the simulation: pair
//! finding skips it on both sides, so it never reaches the solver, never joins
//! an island and never carries an impulse.
//!
//! It runs last in the frame, after debris has destroyed and converted bodies,
//! so every handle it reports still resolves when the caller reads it; see
//! AGENTS.md invariant 7.
//!
//! # Order
//!
//! Events are in slot order of the sensor and then of the other body, so the
//! list is the same on every run. Sensors do not detect each other, and a sensor
//! with no voxels detects nothing.
//!
//! Overlaps past `config.budget.sensor_events` are dropped and counted, per
//! AGENTS.md invariant 4.
//!
//! Allocation: none; `World.init` reserved the list. Errors: none.
//!
//! Complexity: O(sensors * slots) bounding-box tests, plus a lattice scan of
//! each intersection.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const config = @import("../core/config.zig");
const query = @import("../physics/query/query.zig");
const Body = @import("../voxel/Body.zig");
const Stats = @import("Stats.zig");
const World = @import("World.zig");

/// One sensor body overlapping one other body, for the frame it happened in.
///
/// Handles, so an event stays valid after the step that recorded it.
pub const SensorEvent = struct {
    /// The `.sensor` body that was overlapped.
    sensor: Body.Id,
    /// What overlapped it. Never a sensor; sensors do not report each other.
    other: Body.Id,
};

/// Rebuild `world.sensor_events` from the current poses.
pub fn update(world: *World, stats: *Stats) void {
    world.sensor_events.clearRetainingCapacity();
    for (0..world.bodies.slotCount()) |slot| {
        const sensor = world.bodies.atSlot(slot) orelse continue;
        if (sensor.kind != .sensor) continue;
        const box = sensor.worldAabb() orelse continue;
        const sensor_id = world.bodies.idAt(slot);

        for (0..world.bodies.slotCount()) |other_slot| {
            if (other_slot == slot) continue;
            const other = world.bodies.atSlot(other_slot) orelse continue;
            if (other.kind == .sensor) continue;
            const other_box = other.worldAabb() orelse continue;
            if (!box.overlaps(other_box)) continue;
            if (!query.bodiesOverlap(sensor, other)) continue;

            if (world.sensor_events.items.len >= config.budget.sensor_events) {
                stats.sensor_events_dropped += 1;
                continue;
            }
            world.sensor_events.appendAssumeCapacity(.{
                .sensor = sensor_id,
                .other = world.bodies.idAt(other_slot),
            });
        }
    }
    stats.sensor_events = @intCast(world.sensor_events.items.len);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("../core/math.zig");
const material = @import("../voxel/material.zig");
const edit = @import("../voxel/edit.zig");

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

test "a sensor reports what overlaps it and applies no impulse at all" {
    var with = try World.init(testing.allocator);
    defer with.deinit();
    const sensor = try World.testAddCube(&with, .sensor, Vec3.init(0, 3, 0));
    const falling = try World.testAddCube(&with, .dynamic, Vec3.init(0, 6, 0));

    var without = try World.init(testing.allocator);
    defer without.deinit();
    const alone = try World.testAddCube(&without, .dynamic, Vec3.init(0, 6, 0));

    var seen = false;
    for (0..90) |_| {
        _ = try with.step();
        _ = try without.step();
        for (with.sensor_events.items) |e| {
            if (e.sensor.eql(sensor) and e.other.eql(falling)) seen = true;
        }

        const a = with.get(falling).?;
        const b = without.get(alone).?;
        try testing.expectEqual(b.pos, a.pos);
        try testing.expectEqual(b.vel, a.vel);
        try testing.expectEqual(b.rot, a.rot);
        try testing.expectEqual(b.omega, a.omega);
    }

    try testing.expect(seen);
    try testing.expect(with.get(sensor).?.pos.eqlApprox(Vec3.init(0, 3, 0), 0));
}

test "a sensor overlap event names the sensor and the body inside it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const sensor = try World.testAddCube(&w, .sensor, Vec3.init(0, 3, 0));
    const inside = try World.testAddCube(&w, .dynamic, Vec3.init(0, 3, 0));

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 1), stats.sensor_events);
    try testing.expectEqual(@as(u32, 0), stats.sensor_events_dropped);
    try testing.expect(w.sensor_events.items[0].sensor.eql(sensor));
    try testing.expect(w.sensor_events.items[0].other.eql(inside));

    w.get(inside).?.pos = Vec3.init(0, 40, 0);
    const away = try w.step();
    try testing.expectEqual(@as(u32, 0), away.sensor_events);
}

test "a sensor is never a contact and never joins the solve" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try World.testAddCube(&w, .sensor, Vec3.init(0, 3, 0));
    _ = try World.testAddCube(&w, .dynamic, Vec3.init(0, 3, 0));

    const stats = try w.step();
    for (0..w.contact_list.len) |i| {
        const c = w.contact_list.get(i);
        try testing.expect(w.get(c.a).?.kind != .sensor);
        if (!c.b.isNone()) try testing.expect(w.get(c.b).?.kind != .sensor);
    }
    try testing.expect(stats.sensor_events > 0);
}
