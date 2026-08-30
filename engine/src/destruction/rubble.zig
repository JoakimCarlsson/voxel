//! Finding this frame's merge candidates and grouping the adjacent ones.
//!
//! Decides which sleeping bodies are eligible to be absorbed and which of them
//! belong to the same group; `merge.zig` absorbs them.
//!
//! # Eligibility
//!
//! A candidate is a sleeping dynamic body with voxels, small enough for every
//! material it holds: the threshold is the smallest among them, so a body
//! holding any steel merges only at steel's.
//!
//! # Grouping
//!
//! Union-find over candidates whose world bounds, each grown by half
//! `merge_reach`, overlap. The lower index always becomes the root, so the
//! grouping depends on slot order and nothing else.
//!
//! Errors: `error.OutOfMemory`, only past the reserved fragment budget.
//!
//! Complexity: O(slots) to collect, O(candidates^2) to group.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const material = @import("voxel").material;
const Body = @import("physics").Body;
const World = @import("physics").World;
const Scratch = @import("scratch.zig");

/// Largest gap between two rubble bodies' world bounds that still merges, in
/// metres.
pub const merge_reach: f32 = @import("core").constants.voxel_size;

/// One merge candidate: a sleeping body small enough to be absorbed.
pub const Rubble = struct {
    id: Body.Id,
    /// World bounds, already grown by half the merge reach.
    box: Body.Aabb,
    voxels: u32,
    /// Union-find parent, an index into `World.rubble`. Its own index when it
    /// is a root.
    group: u32,
};

/// Voxel count at or below which `body` may be absorbed into a neighbour.
///
/// Costs one comparison for a body already larger than every threshold, and a
/// pass over the voxels otherwise.
pub fn threshold(body: *const Body) u32 {
    if (body.grid.solid > material.fracture.max_rubble_threshold) return 0;
    var least: u32 = material.fracture.max_rubble_threshold;
    var it = body.grid.solidIterator();
    while (it.next()) |item| least = @min(least, material.fracture.rubbleThreshold(item.mat));
    return least;
}

/// Collect this frame's merge candidates into `scratch.rubble`, in slot order.
pub fn collect(world: *World, scratch: *Scratch) !void {
    scratch.rubble.clearRetainingCapacity();
    for (0..world.bodies.slotCount()) |slot| {
        const body = world.bodies.atSlot(slot) orelse continue;
        if (body.kind != .dynamic or !body.asleep) continue;
        if (body.grid.solid == 0) continue;
        if (body.grid.solid > threshold(body)) continue;
        const box = body.worldAabb() orelse continue;
        try scratch.rubble.append(world.gpa, .{
            .id = world.bodies.idAt(slot),
            .box = box.expand(merge_reach * 0.5),
            .voxels = @intCast(body.grid.solid),
            .group = @intCast(scratch.rubble.items.len),
        });
    }
}

/// Union-find root of candidate `i`, with path compression.
pub fn root(rubble: []Rubble, i: u32) u32 {
    var at = i;
    while (rubble[at].group != at) at = rubble[at].group;
    var walk = i;
    while (rubble[walk].group != at) {
        const next = rubble[walk].group;
        rubble[walk].group = at;
        walk = next;
    }
    return at;
}

/// Union every pair of candidates whose grown bounds overlap.
pub fn group(rubble: []Rubble) void {
    for (0..rubble.len) |i| {
        for (i + 1..rubble.len) |j| {
            if (!rubble[i].box.overlaps(rubble[j].box)) continue;
            const a = root(rubble, @intCast(i));
            const b = root(rubble, @intCast(j));
            if (a == b) continue;
            rubble[@max(a, b)].group = @min(a, b);
        }
    }
}

/// Whether group `at` holds anything besides its root.
pub fn hasSibling(rubble: []Rubble, at: u32) bool {
    for (0..rubble.len) |i| {
        if (i != at and root(rubble, @intCast(i)) == at) return true;
    }
    return false;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("core").math;

const Vec3 = math.Vec3;

/// Candidates at `boxes`, each its own group to begin with.
fn candidates(out: []Rubble, boxes: []const Body.Aabb) []Rubble {
    for (boxes, 0..) |box, i| {
        out[i] = .{ .id = .none, .box = box, .voxels = 1, .group = @intCast(i) };
    }
    return out[0..boxes.len];
}

fn boxAt(x: f32, r: f32) Body.Aabb {
    return .{ .min = Vec3.init(x - r, -r, -r), .max = Vec3.init(x + r, r, r) };
}

test "overlapping candidates land in one group, rooted at the lowest index" {
    var storage: [4]Rubble = undefined;
    const rubble = candidates(&storage, &.{ boxAt(0, 1), boxAt(1.5, 1), boxAt(3, 1) });
    group(rubble);

    try testing.expectEqual(@as(u32, 0), root(rubble, 0));
    try testing.expectEqual(@as(u32, 0), root(rubble, 1));
    try testing.expectEqual(@as(u32, 0), root(rubble, 2));
    try testing.expect(hasSibling(rubble, 0));
}

test "candidates that do not touch stay in groups of their own" {
    var storage: [4]Rubble = undefined;
    const rubble = candidates(&storage, &.{ boxAt(0, 1), boxAt(100, 1) });
    group(rubble);

    try testing.expectEqual(@as(u32, 0), root(rubble, 0));
    try testing.expectEqual(@as(u32, 1), root(rubble, 1));
    try testing.expect(!hasSibling(rubble, 0));
    try testing.expect(!hasSibling(rubble, 1));
}

test "grouping the same candidates twice gives the same roots" {
    var first: [8]Rubble = undefined;
    var second: [8]Rubble = undefined;
    const boxes = [_]Body.Aabb{ boxAt(0, 1), boxAt(5, 1), boxAt(1.5, 1), boxAt(5.5, 1) };

    const a = candidates(&first, &boxes);
    const b = candidates(&second, &boxes);
    group(a);
    group(b);

    for (0..boxes.len) |i| {
        try testing.expectEqual(root(a, @intCast(i)), root(b, @intCast(i)));
    }
}
