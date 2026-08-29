//! The spatial index phase: keeping `World.bvh` describing the current poses.
//!
//! One BVH over every body's world bounding box serves the narrowphase's pair
//! finding and every CPU query.
//!
//! # When it is rebuilt
//!
//! Unconditionally at the index phase of each `step`, and again on the first
//! query after the world changed. `step`, `World.addBody`, `World.removeBody`
//! and `World.carveSphere` all mark it stale themselves; a voxel edit applied
//! straight to a `*Body` through `voxel/edit.zig` does not, because `World` is
//! never told, so follow one with `invalidate`. See AGENTS.md invariant 21.
//!
//! Reading `World.bvh` inside a phase before the index phase gets the previous
//! frame's tree.
//!
//! The build is serial and never allocates: `Bvh.reserve` took both budgets in
//! `World.init`. It is byte-identical for a given set of bodies, whatever the
//! frame's worker count.
//!
//! Thread safety: `rebuild` mutates and runs on the thread that owns the frame.
const std = @import("std");
const Bvh = @import("../collision/broadphase/bvh.zig");
const World = @import("../../simulation/world.zig");

/// Rebuild `world.bvh` over every body that has solid voxels, in slot order.
pub fn rebuild(world: *World) Bvh.Stats {
    world.bvh.clear();
    var it = world.bodies.iterator();
    while (it.next()) |e| {
        const box = e.ptr.worldAabb() orelse continue;
        world.bvh.add(box, e.id.index);
    }
    world.index_stale = false;
    return world.bvh.build();
}

/// Mark `world.bvh` as no longer describing the world.
pub fn invalidate(world: *World) void {
    world.index_stale = true;
}

/// Rebuild `world.bvh` if anything has changed since it was last built.
pub fn ensure(world: *World) void {
    if (world.index_stale) _ = rebuild(world);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const config = @import("core").constants;
const material = @import("voxel").material;
const math = @import("core").math;
const edit = @import("../../destruction/damage.zig");

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

test "every body with voxels is in the index, and nothing else is" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    _ = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 5, 0), material.concrete);
    _ = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(3, 5, 0), material.concrete);
    _ = try w.addBody(.dynamic);

    _ = try w.step();

    var expected: u32 = 0;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.worldAabb() != null) expected += 1;
    }
    try testing.expectEqual(expected, @as(u32, @intCast(w.bvh.order.items.len)));
    try testing.expect(w.bvh.nodeCount() > 0);
}

test "the same bodies build a byte-identical tree twice" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 5, 0), material.concrete);
    _ = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(3, 5, 0), material.concrete);

    _ = rebuild(&w);
    var first: std.ArrayList(u8) = .empty;
    defer first.deinit(testing.allocator);
    try first.appendSlice(testing.allocator, std.mem.sliceAsBytes(w.bvh.nodes.items));

    _ = rebuild(&w);
    try testing.expectEqualSlices(u8, first.items, std.mem.sliceAsBytes(w.bvh.nodes.items));
}

test "an edit World cannot see leaves the index stale until it is invalidated" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    _ = try w.get(id).?.fillBox(w.gpa, IVec3.zero, IVec3.init(3, 3, 3), material.concrete);
    try w.get(id).?.refresh(w.gpa);

    ensure(&w);
    try testing.expect(!w.index_stale);

    _ = try w.get(id).?.fillBox(w.gpa, IVec3.zero, IVec3.init(3, 3, 3), material.air);
    try w.get(id).?.refresh(w.gpa);
    try testing.expect(!w.index_stale);

    w.invalidateIndex();
    try testing.expect(w.index_stale);
    ensure(&w);
    try testing.expectEqual(@as(usize, 0), w.bvh.order.items.len);
}

test "adding, removing and carving all mark the index stale themselves" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(3, 3, 3), Vec3.init(0, 5, 0), material.concrete);
    ensure(&w);
    try testing.expect(!w.index_stale);

    _ = try w.addBody(.dynamic);
    try testing.expect(w.index_stale);

    ensure(&w);
    _ = w.carveSphere(w.get(id).?.pos, config.voxel_size * 2);
    try testing.expect(w.index_stale);

    ensure(&w);
    w.removeBody(id);
    try testing.expect(w.index_stale);
}

test "the tree the index phase built is what a query answers from" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(3, 3, 3), Vec3.init(0, 5, 0), material.concrete);
    const at = w.get(id).?.pos;

    _ = try w.step();
    const before = w.bvh.nodeCount();

    const hit = w.raycast(.{ .origin = at.sub(Vec3.init(10, 0, 0)), .dir = Vec3.init(1, 0, 0) }, .{});
    try testing.expect(hit != null);
    try testing.expectEqual(before, w.bvh.nodeCount());
}
