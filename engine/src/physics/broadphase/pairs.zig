//! Pair finding for the narrowphase: which bodies one moving body may touch.
//!
//! Asks the BVH over body boxes for the bodies overlapping the first body's own
//! box, then yields the ones the narrowphase is allowed to test.
//!
//! Complexity: O(awake bodies * log bodies).
//!
//! # Who may be tested
//!
//! Only a dynamic, awake body is a first body; `firstBody` is that test. Every
//! other body but a `.sensor` may be a second body, so a dynamic-dynamic pair is
//! offered in both directions and produces two sets of contact points. A pair of
//! sleeping bodies is skipped.
//!
//! A `.sensor` appears on neither side, so it never reaches the solver, never
//! joins an island and never carries an impulse. `sim/sensors.zig` is what
//! reports what overlaps it.
//!
//! # Order
//!
//! Candidates arrive in slot order, so the contact list is the one an all-pairs
//! scan would produce, in the same order. Boxes tested are counted in
//! `broadphase_aabb_tests` and surviving pairs in `broadphase_candidates`.
//!
//! The tree must describe the bodies in their current pose; `World` rebuilds it
//! immediately before the contact phase.
//!
//! Allocation: none; the caller supplies a `CandidateBuf`. Errors: none.
//!
//! Thread safety: reads only. Two threads may iterate over one tree at once,
//! each with its own buffer.
const std = @import("std");
const config = @import("../../core/config.zig");
const profile = @import("../../core/profile.zig");
const Body = @import("../../voxel/Body.zig");
const Bvh = @import("Bvh.zig");

/// Broadphase candidates one query or one first body may collect. Every body
/// can be a candidate, so nothing is ever dropped for want of room.
pub const CandidateBuf = [config.budget.bodies]u32;

/// Whether `body` may act as the moving side of a pair.
pub fn firstBody(body: *const Body) bool {
    return body.kind == .dynamic and !body.asleep;
}

/// The bodies one first body may be tested against, in slot order.
pub const Candidates = struct {
    bodies: *Body.Map,
    a_id: Body.Id,
    a_asleep: bool,
    slots: []const u32,
    at: usize = 0,

    pub const Entry = struct {
        id: Body.Id,
        body: *Body,
        box: Body.Aabb,
    };

    /// The candidates for first body `a`, whose handle is `a_id` and whose
    /// world box is `a_box`.
    ///
    /// The buffer must be a `CandidateBuf`, so no candidate is ever dropped.
    pub fn against(
        bodies: *Body.Map,
        tree: *const Bvh,
        a_id: Body.Id,
        a: *const Body,
        a_box: Body.Aabb,
        buf: []u32,
    ) Candidates {
        const near = tree.overlapBox(a_box, .broadphase_aabb_tests, buf);
        return .{
            .bodies = bodies,
            .a_id = a_id,
            .a_asleep = a.asleep,
            .slots = near.items,
        };
    }

    /// The next body worth testing, or null when the candidates run out. Each
    /// one is charged to `broadphase_candidates`.
    pub fn next(self: *Candidates) ?Entry {
        while (self.at < self.slots.len) {
            const slot = self.slots[self.at];
            self.at += 1;
            const id = self.bodies.idAt(slot);
            if (id.eql(self.a_id)) continue;
            const b = self.bodies.atSlot(slot) orelse continue;
            if (b.kind == .sensor) continue;
            if (b.kind == .dynamic and b.asleep and self.a_asleep) continue;
            const box = b.worldAabb() orelse continue;
            profile.count(.broadphase_candidates, 1);
            return .{ .id = id, .body = b, .box = box };
        }
        return null;
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("../../core/math.zig");
const material = @import("../../voxel/material.zig");
const edit = @import("../../voxel/edit.zig");
const Chunk = @import("../../voxel/Chunk.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// A handful of bodies drawing from one pool, with a tree over them.
const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    tree: Bvh = .{},

    fn deinit(self: *Fixture) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(testing.allocator);
        self.bodies.deinit(testing.allocator);
        self.tree.deinit(testing.allocator);
        self.pool.deinit(testing.allocator);
    }

    fn addBox(self: *Fixture, kind: Body.Kind, at: Vec3) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try edit.fillBox(testing.allocator, &body, IVec3.zero, IVec3.init(2, 2, 2), material.concrete);
        try body.refresh(testing.allocator);
        body.pos = at;
        const id = try self.bodies.add(testing.allocator, body);
        try self.index();
        return id;
    }

    fn index(self: *Fixture) !void {
        try self.tree.reserve(testing.allocator);
        self.tree.clear();
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            const box = e.ptr.worldAabb() orelse continue;
            self.tree.add(box, e.id.index);
        }
        _ = self.tree.build();
    }

    /// Every candidate offered for the body in `slot`.
    fn candidatesFor(self: *Fixture, slot: usize, out: *std.ArrayList(Body.Id)) !void {
        out.clearRetainingCapacity();
        const a = self.bodies.atSlot(slot).?;
        var buf: CandidateBuf = undefined;
        var it = Candidates.against(
            &self.bodies,
            &self.tree,
            self.bodies.idAt(slot),
            a,
            a.worldAabb().?,
            &buf,
        );
        while (it.next()) |entry| try out.append(testing.allocator, entry.id);
    }
};

test "only a dynamic awake body is a first body" {
    var f: Fixture = .{};
    defer f.deinit();

    const dynamic = try f.addBox(.dynamic, Vec3.zero);
    const static = try f.addBox(.static, Vec3.zero);
    try testing.expect(firstBody(f.bodies.get(dynamic).?));
    try testing.expect(!firstBody(f.bodies.get(static).?));

    f.bodies.get(dynamic).?.asleep = true;
    try testing.expect(!firstBody(f.bodies.get(dynamic).?));
}

test "a sensor is never offered as a candidate and a body is never its own" {
    var f: Fixture = .{};
    defer f.deinit();

    _ = try f.addBox(.dynamic, Vec3.zero);
    const solid = try f.addBox(.static, Vec3.init(0.05, 0, 0));
    const sensor = try f.addBox(.sensor, Vec3.init(0.05, 0, 0));

    var out: std.ArrayList(Body.Id) = .empty;
    defer out.deinit(testing.allocator);
    try f.candidatesFor(0, &out);

    try testing.expectEqual(@as(usize, 1), out.items.len);
    try testing.expect(out.items[0].eql(solid));
    for (out.items) |id| try testing.expect(!id.eql(sensor));
}

test "two sleeping bodies are not offered to each other" {
    var f: Fixture = .{};
    defer f.deinit();

    _ = try f.addBox(.dynamic, Vec3.zero);
    const other = try f.addBox(.dynamic, Vec3.init(0.05, 0, 0));

    var out: std.ArrayList(Body.Id) = .empty;
    defer out.deinit(testing.allocator);
    try f.candidatesFor(0, &out);
    try testing.expectEqual(@as(usize, 1), out.items.len);

    f.bodies.atSlot(0).?.asleep = true;
    f.bodies.get(other).?.asleep = true;
    try f.candidatesFor(0, &out);
    try testing.expectEqual(@as(usize, 0), out.items.len);
}

test "candidates arrive in slot order" {
    var f: Fixture = .{};
    defer f.deinit();

    _ = try f.addBox(.dynamic, Vec3.zero);
    for (0..6) |i| {
        _ = try f.addBox(.static, Vec3.init(@as(f32, @floatFromInt(i)) * 0.02, 0, 0));
    }

    var out: std.ArrayList(Body.Id) = .empty;
    defer out.deinit(testing.allocator);
    try f.candidatesFor(0, &out);

    try testing.expect(out.items.len > 2);
    for (out.items[1..], out.items[0 .. out.items.len - 1]) |now, before| {
        try testing.expect(before.index < now.index);
    }
}
