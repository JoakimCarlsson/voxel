//! A bounding volume hierarchy over body bounding boxes.
//!
//! Serves the contact broadphase, the CPU query API and -- uploaded verbatim --
//! the shader's body loop. `Node` is what `raymarch.comp` reads, byte for byte.
//!
//! Two instances are live: `World.bvh` over `Body.Map` slots at the solver's
//! pose, and `Scene.tree` over `Scene.bodies` indices at the pose the shader is
//! given.
//!
//! # Layout
//!
//! `nodes` is a flat array. Node 0 is the root when `nodeCount` is non-zero.
//! An interior node holds `first` = index of its left child, whose right
//! sibling is `first + 1`, and `count` = 0. A leaf holds `first` = index into
//! `order` and `count` = how many entries there are. `order` holds the payload
//! index each leaf entry refers to: a `Body.Map` slot for the tree `World`
//! builds, a `Scene.bodies` index for the one `render/Scene.zig` builds.
//!
//! `Node` is `std430`-compatible and 32 bytes, two `vec4`s, with `first` and
//! `count` in the `w` lanes: `floatBitsToUint(node.min.w)` in GLSL.
//!
//! # Build
//!
//! `build` rebuilds the whole tree from the items added since `clear`. Splits
//! use binned SAH over the longest axis of the range's centroid bounds, with a
//! median split where the bins give no usable partition. A range of at most
//! `leaf_items`, or one at `max_depth`, becomes a leaf.
//!
//! Building is serial and deterministic: the same items in the same order
//! produce a byte-identical tree, whatever the caller's worker count.
//!
//! Complexity: O(n log n) in item count, with `bins` SAH evaluations per split.
//!
//! # Traversal
//!
//! `overlapBox` and `overlapRay` walk the tree with an explicit stack and write
//! the payload indices they find into a caller slice, ascending. Both charge
//! every box they test to the counter the caller names, and count a candidate
//! the slice had no room for in `Hits.dropped`. A slice of
//! `config.budget.bodies` can never drop one.
//!
//! # Allocation
//!
//! `reserve` takes both budgets up front and `build` never grows them. A build
//! that runs out of nodes stops splitting and emits oversized leaves, reported
//! in `Stats.overflowed` and counted in `bvh_overflows`. See AGENTS.md
//! invariant 4.
//!
//! Thread safety: `build` and `clear` mutate. `overlapBox` and `overlapRay` are
//! read-only and may run on several threads at once over one tree, each with
//! its own output slice.
const std = @import("std");
const config = @import("../../core/config.zig");
const math = @import("../../core/math.zig");
const profile = @import("../../core/profile.zig");
const Body = @import("../../voxel/Body.zig");

const Aabb = Body.Aabb;
const Vec3 = math.Vec3;

/// Items a range may hold and still become a leaf.
pub const leaf_items: u32 = 4;

/// Levels below the root a split may reach. A range deeper than this becomes a
/// leaf however many items it holds, which is what bounds `max_stack`.
pub const max_depth: u32 = 60;

/// Buckets the SAH split evaluates along the chosen axis.
const bins: u32 = 12;

/// One node of the flat tree, as both the CPU traversal and `raymarch.comp`
/// read it. `std430`: two 16-byte vectors.
pub const Node = extern struct {
    /// World-space minimum corner, in metres.
    min: [3]f32,
    /// Interior: index of the left child; the right child is `first + 1`.
    /// Leaf: index into `order` of its first entry.
    first: u32,
    /// World-space maximum corner, in metres.
    max: [3]f32,
    /// Entries in this leaf, or 0 for an interior node.
    count: u32,
};

comptime {
    if (@sizeOf(Node) != 32) @compileError("Bvh.Node must stay std430-compatible");
}

/// One body's contribution to a build: its world box and what the caller wants
/// back for it.
pub const Item = struct {
    box: Aabb,
    /// Payload written to `order`, and returned by every traversal.
    index: u32,
};

/// What the most recent `build` produced.
pub const Stats = struct {
    /// Items the tree was built over.
    items: u32 = 0,
    /// Nodes the tree occupies, the length of `nodes`.
    nodes: u32 = 0,
    /// Longest root-to-leaf path, in nodes. 0 for an empty tree.
    depth: u32 = 0,
    /// Whether `config.budget.bvh_nodes` was reached and some range became a
    /// leaf that should have been split. Not an error.
    overflowed: bool = false,
};

/// Payload indices one traversal found.
pub const Hits = struct {
    /// The written prefix of the caller's slice, ascending.
    items: []const u32,
    /// Candidates the slice had no room for.
    dropped: u32 = 0,
};

const Bvh = @This();

/// Items of the current build, partitioned in place so each leaf is a
/// contiguous range. Valid until the next `clear`.
items: std.ArrayList(Item) = .empty,
nodes: std.ArrayList(Node) = .empty,
/// Payload index per leaf entry, in leaf order. Uploaded to the device beside
/// `nodes`.
order: std.ArrayList(u32) = .empty,
last: Stats = .{},

/// Take both budgets up front, so no later build allocates.
///
/// Errors: `error.OutOfMemory`.
pub fn reserve(self: *Bvh, gpa: std.mem.Allocator) !void {
    try self.items.ensureTotalCapacity(gpa, config.budget.bodies);
    try self.nodes.ensureTotalCapacity(gpa, config.budget.bvh_nodes);
    try self.order.ensureTotalCapacity(gpa, config.budget.bodies);
}

pub fn deinit(self: *Bvh, gpa: std.mem.Allocator) void {
    self.items.deinit(gpa);
    self.nodes.deinit(gpa);
    self.order.deinit(gpa);
    self.* = .{};
}

/// Drop the previous build's items and nodes, keeping the reserved capacity.
pub fn clear(self: *Bvh) void {
    self.items.clearRetainingCapacity();
    self.nodes.clearRetainingCapacity();
    self.order.clearRetainingCapacity();
}

/// Offer one body to the next build.
///
/// Silently refuses an item past `config.budget.bodies`.
pub fn add(self: *Bvh, box: Aabb, index: u32) void {
    if (self.items.items.len >= self.items.capacity) return;
    self.items.appendAssumeCapacity(.{ .box = box, .index = index });
}

/// Nodes the tree occupies. Zero means an empty tree, which every traversal
/// reports no hits for.
pub fn nodeCount(self: *const Bvh) u32 {
    return @intCast(self.nodes.items.len);
}

/// Build the tree over everything `add` was given since `clear`.
///
/// Returns what it produced. Partitions `items` in place, so a payload index
/// only survives in `order` afterwards.
pub fn build(self: *Bvh) Stats {
    const zone = profile.begin(.bvh);
    defer zone.end();

    self.nodes.clearRetainingCapacity();
    self.order.clearRetainingCapacity();

    var stats: Stats = .{ .items = @intCast(self.items.items.len) };
    if (self.items.items.len == 0) {
        self.last = stats;
        return stats;
    }

    self.nodes.appendAssumeCapacity(undefined);
    self.split(0, 0, self.items.items.len, 1, &stats);

    for (self.items.items) |item| self.order.appendAssumeCapacity(item.index);

    stats.nodes = @intCast(self.nodes.items.len);
    self.last = stats;
    profile.count(.bvh_builds, 1);
    profile.count(.bvh_nodes, stats.nodes);
    profile.count(.bvh_depth, stats.depth);
    if (stats.overflowed) profile.count(.bvh_overflows, 1);
    return stats;
}

/// Fill node `at` from items `[from, to)`, recursing into two children unless
/// the range is small enough or the node budget is spent.
fn split(self: *Bvh, at: u32, from: usize, to: usize, depth: u32, stats: *Stats) void {
    const range = self.items.items[from..to];
    const box = boundsOf(range);
    stats.depth = @max(stats.depth, depth);

    const room = self.nodes.items.len + 2 <= self.nodes.capacity and depth < max_depth;
    if (range.len <= leaf_items or !room) {
        stats.overflowed = stats.overflowed or (!room and range.len > leaf_items);
        self.nodes.items[at] = leaf(box, from, range.len);
        return;
    }

    const mid = from + partition(range);
    const left: u32 = @intCast(self.nodes.items.len);
    self.nodes.appendAssumeCapacity(undefined);
    self.nodes.appendAssumeCapacity(undefined);
    self.nodes.items[at] = .{
        .min = .{ box.min.x, box.min.y, box.min.z },
        .first = left,
        .max = .{ box.max.x, box.max.y, box.max.z },
        .count = 0,
    };
    self.split(left, from, mid, depth + 1, stats);
    self.split(left + 1, mid, to, depth + 1, stats);
}

fn leaf(box: Aabb, from: usize, count: usize) Node {
    return .{
        .min = .{ box.min.x, box.min.y, box.min.z },
        .first = @intCast(from),
        .max = .{ box.max.x, box.max.y, box.max.z },
        .count = @intCast(count),
    };
}

/// Reorder `range` so the left child is its prefix, and return how long that
/// prefix is, in `[1, range.len - 1]`.
///
/// Bins the centroids along the longest axis of their bounds and takes the
/// lowest-cost surface-area split. Falls back to the median where every
/// centroid shares a coordinate, so a child is never empty.
fn partition(range: []Item) usize {
    const centroids = centroidBounds(range);
    const axis = longestAxis(centroids);
    const lo = component(centroids.min, axis);
    const hi = component(centroids.max, axis);
    if (hi - lo <= 0) return range.len / 2;

    const scale = @as(f32, @floatFromInt(bins)) / (hi - lo);
    var counts: [bins]u32 = @splat(0);
    var boxes: [bins]Aabb = @splat(empty_box);
    for (range) |item| {
        const b = binOf(centroid(item.box), axis, lo, scale);
        counts[b] += 1;
        boxes[b] = merge(boxes[b], item.box);
    }

    var best_cost = std.math.floatMax(f32);
    var best_bin: u32 = 0;
    var cut: u32 = 1;
    while (cut < bins) : (cut += 1) {
        var left_box = empty_box;
        var left_n: u32 = 0;
        for (0..cut) |i| {
            if (counts[i] == 0) continue;
            left_box = merge(left_box, boxes[i]);
            left_n += counts[i];
        }
        var right_box = empty_box;
        var right_n: u32 = 0;
        for (cut..bins) |i| {
            if (counts[i] == 0) continue;
            right_box = merge(right_box, boxes[i]);
            right_n += counts[i];
        }
        if (left_n == 0 or right_n == 0) continue;
        const cost = surfaceArea(left_box) * @as(f32, @floatFromInt(left_n)) +
            surfaceArea(right_box) * @as(f32, @floatFromInt(right_n));
        if (cost < best_cost) {
            best_cost = cost;
            best_bin = cut;
        }
    }
    if (best_bin == 0) return range.len / 2;

    var i: usize = 0;
    var j: usize = range.len;
    while (i < j) {
        if (binOf(centroid(range[i].box), axis, lo, scale) < best_bin) {
            i += 1;
        } else {
            j -= 1;
            std.mem.swap(Item, &range[i], &range[j]);
        }
    }
    if (i == 0 or i == range.len) return range.len / 2;
    return i;
}

fn binOf(c: Vec3, axis: u2, lo: f32, scale: f32) u32 {
    const t = (component(c, axis) - lo) * scale;
    const idx: i32 = @intFromFloat(@floor(t));
    return @intCast(std.math.clamp(idx, 0, @as(i32, bins - 1)));
}

const empty_box: Aabb = .{
    .min = .{ .x = std.math.floatMax(f32), .y = std.math.floatMax(f32), .z = std.math.floatMax(f32) },
    .max = .{ .x = -std.math.floatMax(f32), .y = -std.math.floatMax(f32), .z = -std.math.floatMax(f32) },
};

fn merge(a: Aabb, b: Aabb) Aabb {
    return .{
        .min = Vec3.init(@min(a.min.x, b.min.x), @min(a.min.y, b.min.y), @min(a.min.z, b.min.z)),
        .max = Vec3.init(@max(a.max.x, b.max.x), @max(a.max.y, b.max.y), @max(a.max.z, b.max.z)),
    };
}

fn boundsOf(range: []const Item) Aabb {
    var box = empty_box;
    for (range) |item| box = merge(box, item.box);
    return box;
}

fn centroid(box: Aabb) Vec3 {
    return box.min.add(box.max).scale(0.5);
}

fn centroidBounds(range: []const Item) Aabb {
    var box = empty_box;
    for (range) |item| {
        const c = centroid(item.box);
        box = merge(box, .{ .min = c, .max = c });
    }
    return box;
}

fn surfaceArea(box: Aabb) f32 {
    const d = box.max.sub(box.min);
    if (d.x < 0 or d.y < 0 or d.z < 0) return 0;
    return 2 * (d.x * d.y + d.y * d.z + d.z * d.x);
}

fn longestAxis(box: Aabb) u2 {
    const d = box.max.sub(box.min);
    if (d.x >= d.y and d.x >= d.z) return 0;
    if (d.y >= d.z) return 1;
    return 2;
}

fn component(v: Vec3, axis: u2) f32 {
    return switch (axis) {
        0 => v.x,
        1 => v.y,
        else => v.z,
    };
}

// -- traversal ---------------------------------------------------------------

/// Deepest traversal stack a tree can need: one sibling per level, plus the
/// root. Mirrors `BVH_STACK` in `raymarch.comp`.
pub const max_stack: usize = max_depth + 2;

/// Payload indices whose box overlaps `box`, ascending, into `out`.
///
///   tests: counter charged one per node and per item box tested
///
/// Touching faces count as overlapping, matching `Body.Aabb.overlaps`.
///
/// Allocation: none. Errors: none.
///
/// Complexity: O(log n) node tests plus the leaves that survive.
pub fn overlapBox(self: *const Bvh, box: Aabb, tests: profile.Counter, out: []u32) Hits {
    var found = Found{ .out = out };
    var stack: [max_stack]u32 = undefined;
    var top: usize = 0;
    if (self.nodes.items.len == 0) return found.finish();
    stack[top] = 0;
    top += 1;

    while (top > 0) {
        top -= 1;
        const node = self.nodes.items[stack[top]];
        profile.count(tests, 1);
        if (!overlapsNode(node, box)) continue;
        if (node.count != 0) {
            for (self.items.items[node.first..][0..node.count]) |item| {
                profile.count(tests, 1);
                if (box.overlaps(item.box)) found.push(item.index);
            }
            continue;
        }
        stack[top] = node.first;
        stack[top + 1] = node.first + 1;
        top += 2;
    }
    return found.finish();
}

/// Payload indices whose box, grown by `margin` on every side, the segment
/// from `origin` along `dir` for `max_distance` crosses, ascending, into `out`.
///
///   dir:          need not be normalised; `max_distance` is in multiples of
///                 its length
///   margin:       half-extents of a swept shape, or `Vec3.zero` for a ray
///   tests:        counter charged one per node and per item box tested
///
/// Reports every item whose grown box the segment enters, which is a superset
/// of what a finer test on the same items would accept.
///
/// Allocation: none. Errors: none.
///
/// Complexity: O(log n) node tests plus the leaves the segment crosses.
pub fn overlapRay(
    self: *const Bvh,
    origin: Vec3,
    dir: Vec3,
    max_distance: f32,
    margin: Vec3,
    tests: profile.Counter,
    out: []u32,
) Hits {
    var found = Found{ .out = out };
    var stack: [max_stack]u32 = undefined;
    var top: usize = 0;
    if (self.nodes.items.len == 0) return found.finish();
    stack[top] = 0;
    top += 1;

    const inv = Vec3.init(invOf(dir.x), invOf(dir.y), invOf(dir.z));
    while (top > 0) {
        top -= 1;
        const node = self.nodes.items[stack[top]];
        profile.count(tests, 1);
        if (!crossesNode(node, origin, inv, max_distance, margin)) continue;
        if (node.count != 0) {
            for (self.items.items[node.first..][0..node.count]) |item| {
                profile.count(tests, 1);
                if (crosses(item.box, origin, inv, max_distance, margin)) found.push(item.index);
            }
            continue;
        }
        stack[top] = node.first;
        stack[top + 1] = node.first + 1;
        top += 2;
    }
    return found.finish();
}

/// Collector that keeps `out` ascending and, once it is full, keeps the lowest
/// payload indices and counts the rest as dropped.
const Found = struct {
    out: []u32,
    len: usize = 0,
    dropped: u32 = 0,

    fn push(self: *Found, index: u32) void {
        if (self.out.len == 0) {
            self.dropped += 1;
            return;
        }
        var at = self.len;
        while (at > 0 and self.out[at - 1] > index) : (at -= 1) {}
        if (at >= self.out.len) {
            self.dropped += 1;
            return;
        }
        var i = @min(self.len, self.out.len - 1);
        while (i > at) : (i -= 1) self.out[i] = self.out[i - 1];
        self.out[at] = index;
        if (self.len >= self.out.len) {
            self.dropped += 1;
            return;
        }
        self.len += 1;
    }

    fn finish(self: *Found) Hits {
        return .{ .items = self.out[0..self.len], .dropped = self.dropped };
    }
};

fn nodeBox(node: Node) Aabb {
    return .{
        .min = Vec3.init(node.min[0], node.min[1], node.min[2]),
        .max = Vec3.init(node.max[0], node.max[1], node.max[2]),
    };
}

fn overlapsNode(node: Node, box: Aabb) bool {
    return nodeBox(node).overlaps(box);
}

fn crossesNode(node: Node, origin: Vec3, inv: Vec3, max_distance: f32, margin: Vec3) bool {
    return crosses(nodeBox(node), origin, inv, max_distance, margin);
}

fn invOf(x: f32) f32 {
    return if (x != 0) 1.0 / x else std.math.floatMax(f32);
}

/// Whether the segment enters `box` grown by `margin` within `max_distance`.
fn crosses(box: Aabb, origin: Vec3, inv: Vec3, max_distance: f32, margin: Vec3) bool {
    const lo = box.min.sub(margin);
    const hi = box.max.add(margin);
    var t0: f32 = 0;
    var t1: f32 = max_distance;

    inline for (.{ 0, 1, 2 }) |axis| {
        const a = (component(lo, axis) - component(origin, axis)) * component(inv, axis);
        const b = (component(hi, axis) - component(origin, axis)) * component(inv, axis);
        t0 = @max(t0, @min(a, b));
        t1 = @min(t1, @max(a, b));
    }
    return t0 <= t1;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

fn boxAt(x: f32, y: f32, z: f32, r: f32) Aabb {
    return .{
        .min = Vec3.init(x - r, y - r, z - r),
        .max = Vec3.init(x + r, y + r, z + r),
    };
}

/// A tree over `n` unit boxes strung along +X, one metre apart.
fn lineTree(gpa: std.mem.Allocator, n: u32) !Bvh {
    var tree: Bvh = .{};
    try tree.reserve(gpa);
    var i: u32 = 0;
    while (i < n) : (i += 1) tree.add(boxAt(@floatFromInt(i), 0, 0, 0.25), i);
    _ = tree.build();
    return tree;
}

test "an empty tree has no nodes and finds nothing" {
    var tree: Bvh = .{};
    defer tree.deinit(testing.allocator);
    try tree.reserve(testing.allocator);

    const stats = tree.build();
    try testing.expectEqual(@as(u32, 0), stats.nodes);

    var out: [4]u32 = undefined;
    try testing.expectEqual(@as(usize, 0), tree.overlapBox(boxAt(0, 0, 0, 100), .query_aabb_tests, &out).items.len);
    try testing.expectEqual(
        @as(usize, 0),
        tree.overlapRay(Vec3.zero, Vec3.init(1, 0, 0), 100, Vec3.zero, .query_aabb_tests, &out).items.len,
    );
}

test "every item lands in exactly one leaf" {
    var tree = try lineTree(testing.allocator, 100);
    defer tree.deinit(testing.allocator);

    var seen: [100]bool = @splat(false);
    for (tree.order.items) |index| {
        try testing.expect(!seen[index]);
        seen[index] = true;
    }
    try testing.expectEqual(@as(usize, 100), tree.order.items.len);
    for (seen) |s| try testing.expect(s);
}

test "a box query returns what a linear scan returns, in the same order" {
    var tree = try lineTree(testing.allocator, 200);
    defer tree.deinit(testing.allocator);

    const box = boxAt(70.5, 0, 0, 3.0);
    var expected: [200]u32 = undefined;
    var n: usize = 0;
    for (0..200) |i| {
        if (box.overlaps(boxAt(@floatFromInt(i), 0, 0, 0.25))) {
            expected[n] = @intCast(i);
            n += 1;
        }
    }

    var out: [200]u32 = undefined;
    const hits = tree.overlapBox(box, .query_aabb_tests, &out);
    try testing.expectEqualSlices(u32, expected[0..n], hits.items);
    try testing.expectEqual(@as(u32, 0), hits.dropped);
}

test "a ray query returns every box on the line and nothing off it" {
    var tree = try lineTree(testing.allocator, 200);
    defer tree.deinit(testing.allocator);

    var out: [200]u32 = undefined;
    const along = tree.overlapRay(Vec3.init(-5, 0, 0), Vec3.init(1, 0, 0), 1000, Vec3.zero, .query_aabb_tests, &out);
    try testing.expectEqual(@as(usize, 200), along.items.len);
    for (along.items, 0..) |index, i| try testing.expectEqual(@as(u32, @intCast(i)), index);

    const beside = tree.overlapRay(Vec3.init(-5, 9, 0), Vec3.init(1, 0, 0), 1000, Vec3.zero, .query_aabb_tests, &out);
    try testing.expectEqual(@as(usize, 0), beside.items.len);

    const swept = tree.overlapRay(Vec3.init(-5, 9, 0), Vec3.init(1, 0, 0), 1000, Vec3.splat(9), .query_aabb_tests, &out);
    try testing.expectEqual(@as(usize, 200), swept.items.len);
}

test "max_distance stops a ray query short" {
    var tree = try lineTree(testing.allocator, 50);
    defer tree.deinit(testing.allocator);

    var out: [50]u32 = undefined;
    const hits = tree.overlapRay(Vec3.init(-1, 0, 0), Vec3.init(1, 0, 0), 6.0, Vec3.zero, .query_aabb_tests, &out);
    try testing.expectEqualSlices(u32, &.{ 0, 1, 2, 3, 4, 5 }, hits.items);
}

test "a full output slice keeps the lowest indices and counts the rest" {
    var tree = try lineTree(testing.allocator, 40);
    defer tree.deinit(testing.allocator);

    var out: [3]u32 = undefined;
    const hits = tree.overlapBox(boxAt(20, 0, 0, 100), .query_aabb_tests, &out);
    try testing.expectEqualSlices(u32, &.{ 0, 1, 2 }, hits.items);
    try testing.expectEqual(@as(u32, 37), hits.dropped);
}

test "the same items build a byte-identical tree twice" {
    var a = try lineTree(testing.allocator, 300);
    defer a.deinit(testing.allocator);
    var b = try lineTree(testing.allocator, 300);
    defer b.deinit(testing.allocator);

    try testing.expectEqualSlices(u8, std.mem.sliceAsBytes(a.nodes.items), std.mem.sliceAsBytes(b.nodes.items));
    try testing.expectEqualSlices(u32, a.order.items, b.order.items);
}

test "a tree over coincident boxes still splits and finds them all" {
    var tree: Bvh = .{};
    defer tree.deinit(testing.allocator);
    try tree.reserve(testing.allocator);
    for (0..64) |i| tree.add(boxAt(1, 2, 3, 0.5), @intCast(i));
    const stats = tree.build();
    try testing.expect(!stats.overflowed);
    try testing.expect(stats.nodes > 1);

    var out: [64]u32 = undefined;
    try testing.expectEqual(@as(usize, 64), tree.overlapBox(boxAt(1, 2, 3, 0.1), .query_aabb_tests, &out).items.len);
}

test "depth stays logarithmic on a well spread set" {
    var tree = try lineTree(testing.allocator, 1024);
    defer tree.deinit(testing.allocator);
    try testing.expect(tree.last.depth <= 2 * std.math.log2_int(u32, 1024));
    try testing.expect(tree.last.nodes < 2 * 1024);
}
