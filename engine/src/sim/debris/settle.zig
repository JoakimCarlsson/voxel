//! Converting settled rubble back into static geometry.
//!
//! A sleeping body that has rested on static geometry for `config.settle_time`
//! becomes static, so it leaves the solver, leaves the island partition, and
//! stops being a first body for pair finding.
//!
//! Each converted body gets `Body.settled`, which keeps the collapse phase from
//! promoting it straight back to dynamic; see AGENTS.md invariant 17. It is not
//! marked dirty, since its voxels have not changed, but its mass properties are
//! recomputed in place.
//!
//! Sleepers overlapping a body that just settled are woken to earn a fresh
//! support verdict, so a heap settles upwards a layer at a time. A sleeper
//! already resting on static geometry is left alone; its verdict cannot
//! change.
//!
//! Complexity: O(slots), plus O(slots) per body settled.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const config = @import("../../core/config.zig");
const rubble = @import("rubble.zig");
const Body = @import("../../voxel/Body.zig");
const Stats = @import("../Stats.zig");
const World = @import("../World.zig");

/// Convert every sleeping, statically supported body that has waited out
/// `config.settle_time` back into static geometry.
pub fn bodies(world: *World, stats: *Stats) void {
    for (0..world.bodies.slotCount()) |slot| {
        const body = world.bodies.atSlot(slot) orelse continue;
        if (body.kind != .dynamic or !body.asleep) continue;
        if (!body.rests_on_static) continue;
        if (body.settle_timer < config.settle_time) continue;

        const box = (body.worldAabb() orelse continue).expand(rubble.merge_reach);
        body.kind = .static;
        body.settled = true;
        body.recomputeMass();
        stats.bodies_settled += 1;
        wakeOverlapping(world, box, slot);
    }
}

/// Wake every sleeping dynamic body whose bounds meet `box`, except slot
/// `except` and except those already resting on static geometry.
fn wakeOverlapping(world: *World, box: Body.Aabb, except: usize) void {
    for (0..world.bodies.slotCount()) |slot| {
        if (slot == except) continue;
        const other = world.bodies.atSlot(slot) orelse continue;
        if (other.kind != .dynamic or !other.asleep) continue;
        if (other.rests_on_static) continue;
        const other_box = other.worldAabb() orelse continue;
        if (!box.overlaps(other_box)) continue;
        other.wake();
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("../../voxel/material.zig");
const math = @import("../../core/math.zig");
const edit = @import("../../voxel/edit.zig");

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

test "a body asleep on static ground becomes static and stays static" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 0.16, 0), material.concrete);

    var settled_at: ?usize = null;
    for (0..300) |frame| {
        _ = try w.step();
        if (settled_at == null and w.get(id).?.kind == .static) settled_at = frame;
    }

    try testing.expect(settled_at != null);
    try testing.expect(w.get(id).?.settled);
    try testing.expectEqual(@as(f32, 0), w.get(id).?.inv_mass);

    w.get(id).?.dirty = true;
    const stats = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(id).?.kind);
    try testing.expectEqual(@as(u32, 0), stats.splits);
}

test "a settled body that is shot relabels and falls again" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(2, 4, 2), Vec3.init(0, 0.26, 0), material.concrete);
    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(id).?.kind);

    const middle = w.get(id).?.voxelCenterWorld(IVec3.init(1, 2, 1));
    _ = w.carveSphere(middle, 1.8 * config.voxel_size);
    try testing.expect(!w.get(id).?.settled);

    const split = try w.step();
    try testing.expectEqual(@as(u32, 1), split.splits);
    try testing.expectEqual(@as(u32, 1), split.fragments_created);

    var it = w.bodies.iterator();
    while (it.next()) |e| {
        try testing.expectEqual(Body.Kind.dynamic, e.ptr.kind);
        try testing.expect(!e.ptr.settled);
    }
}

test "a body resting on a dynamic body settles only after the one under it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const lower = try World.testAddBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 0.26, 0), material.concrete);
    const upper = try World.testAddBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 0.77, 0), material.concrete);

    var lower_at: ?usize = null;
    var upper_at: ?usize = null;
    for (0..900) |frame| {
        _ = try w.step();
        if (lower_at == null and w.get(lower).?.kind == .static) lower_at = frame;
        if (upper_at == null and w.get(upper).?.kind == .static) upper_at = frame;
    }

    try testing.expect(lower_at != null);
    try testing.expect(upper_at != null);
    try testing.expect(upper_at.? > lower_at.?);
}

test "shooting away its support drops settled debris" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const pillar = try w.addBody(.static);
    {
        const body = w.get(pillar).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(2, 19, 2), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = false;
    }
    const top = w.get(pillar).?.voxelCenterWorld(IVec3.init(1, 19, 1));
    const block = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(top.x, top.y + 0.2, top.z), material.concrete);

    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(block).?.kind);
    const y_settled = w.get(block).?.pos.y;

    _ = w.carveSphere(w.get(pillar).?.voxelCenterWorld(IVec3.init(1, 10, 1)), 0.35);

    try testing.expectEqual(Body.Kind.dynamic, w.get(block).?.kind);
    try testing.expect(!w.get(block).?.asleep);
    try testing.expect(!w.get(block).?.settled);
    try testing.expect(w.get(block).?.inv_mass > 0);

    for (0..180) |_| _ = try w.step();
    try testing.expect(w.get(block).?.pos.y < y_settled - 0.5);
}

test "carving one body leaves settled debris elsewhere alone" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const near = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 0.16, 0), material.concrete);
    const far = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(6, 0.16, 0), material.concrete);

    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(near).?.kind);
    try testing.expectEqual(Body.Kind.static, w.get(far).?.kind);

    _ = w.carveSphere(w.get(near).?.pos, 0.2);

    try testing.expectEqual(Body.Kind.static, w.get(far).?.kind);
    try testing.expect(w.get(far).?.settled);
}
