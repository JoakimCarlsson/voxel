//! The body-candidate step every spatial query goes through.
//!
//! Collects the bodies the BVH offers for a region or a segment, then yields
//! each one that passes the filter and still has solid voxels, in ascending slot
//! order. The tree charges `query_aabb_tests` for every box it tested.
//!
//! A tree box test rejects only bodies the finer test would also reject, so
//! every answer built on this is the one a scan over every body gives, and slot
//! order makes a tie in distance resolve the same way twice.
//!
//! `broadphase/pairs.zig` is the narrowphase's equivalent, selecting on pair
//! eligibility instead of on a `Filter`.
//!
//! Allocation: none; the caller supplies a `CandidateBuf`. Errors: none.
//!
//! Thread safety: reads only.
const std = @import("std");
const math = @import("../../core/math.zig");
const broadphase = @import("../broadphase/broadphase.zig");
const filter_mod = @import("filter.zig");
const ray_mod = @import("../ray.zig");
const Body = @import("../../voxel/Body.zig");

const Bvh = broadphase.Bvh;
const Filter = filter_mod.Filter;
const Ray = ray_mod.Ray;
const Vec3 = math.Vec3;

/// Broadphase candidates one query may collect. Every body can be a candidate,
/// so nothing is ever dropped for want of room.
pub const CandidateBuf = broadphase.CandidateBuf;

/// The bodies a query should look at, in slot order.
pub const Candidates = struct {
    bodies: *Body.Map,
    filter: Filter,
    slots: []const u32,
    at: usize = 0,

    pub const Entry = struct {
        id: Body.Id,
        body: *Body,
        box: Body.Aabb,
    };

    /// Bodies whose world box overlaps `region`.
    pub fn inRegion(
        bodies: *Body.Map,
        tree: *const Bvh,
        filter: Filter,
        region: Body.Aabb,
        buf: []u32,
    ) Candidates {
        const hits = tree.overlapBox(region, .query_aabb_tests, buf);
        return .{ .bodies = bodies, .filter = filter, .slots = hits.items };
    }

    /// Bodies whose world box, grown by `margin`, the segment crosses.
    pub fn alongRay(
        bodies: *Body.Map,
        tree: *const Bvh,
        filter: Filter,
        ray: Ray,
        margin: Vec3,
        buf: []u32,
    ) Candidates {
        const hits = tree.overlapRay(
            ray.origin,
            ray.dir,
            ray.max_distance,
            margin,
            .query_aabb_tests,
            buf,
        );
        return .{ .bodies = bodies, .filter = filter, .slots = hits.items };
    }

    /// The next body worth testing, or null when the candidates run out.
    pub fn next(self: *Candidates) ?Entry {
        while (self.at < self.slots.len) {
            const slot = self.slots[self.at];
            self.at += 1;
            const body = self.bodies.atSlot(slot) orelse continue;
            if (!self.filter.kinds.has(body.kind)) continue;
            if (body.layer & self.filter.mask == 0) continue;
            const id = self.bodies.idAt(slot);
            if (id.eql(self.filter.ignore)) continue;
            const box = body.worldAabb() orelse continue;
            return .{ .id = id, .body = body, .box = box };
        }
        return null;
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const config = @import("../../core/config.zig");
const material = @import("../../voxel/material.zig");
const edit = @import("../../voxel/edit.zig");
const Chunk = @import("../../voxel/Chunk.zig");

const IVec3 = math.IVec3;

/// A world of bodies drawing from one pool, built without a `World`, shared by
/// every test in `query/`.
pub const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    tree: Bvh = .{},

    pub fn deinit(self: *Fixture) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(testing.allocator);
        self.bodies.deinit(testing.allocator);
        self.tree.deinit(testing.allocator);
        self.pool.deinit(testing.allocator);
    }

    /// Rebuild the broadphase tree. Every query needs one describing the
    /// bodies as they are now, so call this after moving or turning one.
    pub fn index(self: *Fixture) void {
        self.tree.reserve(testing.allocator) catch unreachable;
        self.tree.clear();
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            const box = e.ptr.worldAabb() orelse continue;
            self.tree.add(box, e.id.index);
        }
        _ = self.tree.build();
    }

    /// A refreshed body of `kind` filling the lattice box `[lo, hi]`, with its
    /// centre of mass at `at`.
    pub fn addBox(self: *Fixture, kind: Body.Kind, lo: IVec3, hi: IVec3, at: Vec3) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try edit.fillBox(testing.allocator, &body, lo, hi, material.concrete);
        try body.refresh(testing.allocator);
        body.pos = at;
        const id = try self.bodies.add(testing.allocator, body);
        self.index();
        return id;
    }

    /// A grid of small dynamic bodies plus one large static floor, enough that
    /// the tree has real interior nodes.
    pub fn addCluster(self: *Fixture) !void {
        _ = try self.addBox(.static, IVec3.init(-8, -3, -8), IVec3.init(24, -2, 24), Vec3.zero);
        var i: i32 = 0;
        while (i < 24) : (i += 1) {
            const at = Vec3.init(
                @as(f32, @floatFromInt(@mod(i, 5))) * 0.7,
                @as(f32, @floatFromInt(@divFloor(i, 5))) * 0.6,
                @as(f32, @floatFromInt(@mod(i, 3))) * 0.9,
            );
            _ = try self.addBox(.dynamic, IVec3.zero, IVec3.init(3, 3, 3), at);
        }
    }

    /// A tree holding the body in `slot` alone, so a query over it looks at
    /// that body and no other.
    pub fn soloTree(self: *Fixture, slot: usize, out: *Bvh) void {
        out.reserve(testing.allocator) catch unreachable;
        out.clear();
        const body = self.bodies.atSlot(slot).?;
        if (body.worldAabb()) |box| out.add(box, self.bodies.idAt(slot).index);
        _ = out.build();
    }
};

/// The handles `Candidates.inRegion` offers over the whole world, in order.
fn inRegion(f: *Fixture, filter: Filter, out: *std.ArrayList(Body.Id)) !void {
    out.clearRetainingCapacity();
    var buf: CandidateBuf = undefined;
    const everywhere: Body.Aabb = .{ .min = Vec3.splat(-1000), .max = Vec3.splat(1000) };
    var it = Candidates.inRegion(&f.bodies, &f.tree, filter, everywhere, &buf);
    while (it.next()) |entry| try out.append(testing.allocator, entry.id);
}

test "the layer mask, the kind set and the ignored body all reject a candidate" {
    var f: Fixture = .{};
    defer f.deinit();

    const first = try f.addBox(.static, IVec3.zero, IVec3.init(1, 1, 1), Vec3.zero);
    const second = try f.addBox(.dynamic, IVec3.zero, IVec3.init(1, 1, 1), Vec3.init(5, 0, 0));
    f.bodies.get(first).?.layer = 0b01;
    f.bodies.get(second).?.layer = 0b10;

    var out: std.ArrayList(Body.Id) = .empty;
    defer out.deinit(testing.allocator);

    try inRegion(&f, .{}, &out);
    try testing.expectEqual(@as(usize, 2), out.items.len);

    try inRegion(&f, .{ .mask = 0b10 }, &out);
    try testing.expectEqual(@as(usize, 1), out.items.len);
    try testing.expect(out.items[0].eql(second));

    try inRegion(&f, .{ .ignore = first }, &out);
    try testing.expectEqual(@as(usize, 1), out.items.len);
    try testing.expect(out.items[0].eql(second));

    try inRegion(&f, .{ .kinds = .sensors }, &out);
    try testing.expectEqual(@as(usize, 0), out.items.len);
}

test "a body with no voxels is never a candidate" {
    var f: Fixture = .{};
    defer f.deinit();

    _ = try f.addBox(.static, IVec3.zero, IVec3.init(1, 1, 1), Vec3.zero);
    const empty = try f.bodies.add(testing.allocator, Body.init(&f.pool, .static));
    f.index();

    var out: std.ArrayList(Body.Id) = .empty;
    defer out.deinit(testing.allocator);
    try inRegion(&f, .{}, &out);

    try testing.expectEqual(@as(usize, 1), out.items.len);
    try testing.expect(!out.items[0].eql(empty));
}

test "candidates along a ray arrive in slot order whatever the tree hands over" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.addCluster();

    var buf: CandidateBuf = undefined;
    var it = Candidates.alongRay(&f.bodies, &f.tree, .{}, .{
        .origin = Vec3.init(-6, 0.05, 0.05),
        .dir = Vec3.init(1, 0, 0),
        .max_distance = 60,
    }, Vec3.splat(0.5), &buf);

    var previous: ?u24 = null;
    var seen: usize = 0;
    while (it.next()) |entry| {
        if (previous) |p| try testing.expect(p < entry.id.index);
        previous = entry.id.index;
        seen += 1;
    }
    try testing.expect(seen > 1);
    try testing.expect(config.budget.bodies >= f.bodies.slotCount());
}
