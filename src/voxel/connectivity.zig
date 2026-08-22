//! Connected-component labelling over a voxel grid, and the anchoring test that
//! decides what falls.
//!
//! This is the collapse pass. After a destructive edit, label the components of
//! the affected body: components still touching an anchor stay where they are,
//! components that lost their connection become dynamic bodies. That alone is
//! most of the feel of a destruction engine; the stress model is what turns
//! "stands until disconnected" into "sags, groans, then goes".
//!
//! Connectivity is 6-connected. 26-connectivity would keep structures joined
//! through voxels that only touch at a corner, which reads as wrong: a wall
//! hanging off a single diagonal contact should fall.
const std = @import("std");
const math = @import("../math.zig");
const Chunk = @import("Chunk.zig");
const profile = @import("../core/profile.zig");
const Grid = @import("Grid.zig");
const Body = @import("Body.zig");

const IVec3 = math.IVec3;

pub const Component = struct {
    /// Every voxel in the component.
    voxels: std.ArrayList(IVec3) = .empty,
    /// True when at least one voxel satisfied the anchor test.
    anchored: bool = false,

    pub fn deinit(self: *Component, gpa: std.mem.Allocator) void {
        self.voxels.deinit(gpa);
        self.* = undefined;
    }

    pub fn size(self: *const Component) u32 {
        return @intCast(self.voxels.items.len);
    }
};

pub const Labeling = struct {
    components: std.ArrayList(Component) = .empty,

    pub fn deinit(self: *Labeling, gpa: std.mem.Allocator) void {
        for (self.components.items) |*c| c.deinit(gpa);
        self.components.deinit(gpa);
        self.* = undefined;
    }

    /// True when the body is still one piece, which is the common case and the
    /// one worth short-circuiting on.
    pub fn isIntact(self: *const Labeling) bool {
        return self.components.items.len <= 1;
    }

    pub fn unanchoredCount(self: *const Labeling) u32 {
        var n: u32 = 0;
        for (self.components.items) |c| {
            if (!c.anchored) n += 1;
        }
        return n;
    }

    /// Index of the largest anchored component, if any. That component is the
    /// one that keeps the original body identity, so the world does not get
    /// renamed out from under anything holding a handle to it.
    pub fn largestAnchored(self: *const Labeling) ?usize {
        var best: ?usize = null;
        for (self.components.items, 0..) |c, i| {
            if (!c.anchored) continue;
            if (best == null or c.voxels.items.len > self.components.items[best.?].voxels.items.len) {
                best = i;
            }
        }
        return best;
    }
};

/// Per-chunk visited bitset, mirroring the grid's own occupancy layout so the
/// flood fill stays in the same access pattern as the data it walks.
const Visited = struct {
    map: std.AutoHashMapUnmanaged(IVec3, *[Chunk.row_count]Chunk.Row) = .empty,
    gpa: std.mem.Allocator,

    fn deinit(self: *Visited) void {
        var it = self.map.valueIterator();
        while (it.next()) |v| self.gpa.destroy(v.*);
        self.map.deinit(self.gpa);
    }

    fn rowsFor(self: *Visited, coord: IVec3) !*[Chunk.row_count]Chunk.Row {
        const gop = try self.map.getOrPut(self.gpa, coord);
        if (!gop.found_existing) {
            const rows = try self.gpa.create([Chunk.row_count]Chunk.Row);
            rows.* = @splat(0);
            gop.value_ptr.* = rows;
        }
        return gop.value_ptr.*;
    }

    fn isSet(self: *Visited, v: IVec3) bool {
        const rows = self.map.get(Chunk.chunkCoord(v)) orelse return false;
        const l = Chunk.localCoord(v);
        const bit: Chunk.Row = @as(Chunk.Row, 1) << @intCast(l.x);
        return rows[Chunk.rowIndex(@intCast(l.y), @intCast(l.z))] & bit != 0;
    }

    /// Mark visited, returning true if it was not already marked.
    fn mark(self: *Visited, v: IVec3) !bool {
        const rows = try self.rowsFor(Chunk.chunkCoord(v));
        const l = Chunk.localCoord(v);
        const bit: Chunk.Row = @as(Chunk.Row, 1) << @intCast(l.x);
        const ri = Chunk.rowIndex(@intCast(l.y), @intCast(l.z));
        if (rows[ri] & bit != 0) return false;
        rows[ri] |= bit;
        return true;
    }
};

/// Label the components of `grid`.
///
/// `anchor` is anything with a method `isAnchor(IVec3) bool`, checked at
/// comptime. Passing the predicate as a duck-typed value rather than a function
/// pointer lets the check inline into the flood fill.
pub fn label(gpa: std.mem.Allocator, grid: *const Grid, anchor: anytype) !Labeling {
    const zone = profile.begin(.label);
    defer zone.end();
    profile.count(.labeled_voxels, grid.solid);

    var out: Labeling = .{};
    errdefer out.deinit(gpa);

    if (grid.isEmpty()) return out;

    var visited: Visited = .{ .gpa = gpa };
    defer visited.deinit();

    var queue: std.ArrayList(IVec3) = .empty;
    defer queue.deinit(gpa);

    var it = grid.solidIterator();
    while (it.next()) |item| {
        if (visited.isSet(item.coord)) continue;

        var comp: Component = .{};
        errdefer comp.deinit(gpa);

        queue.clearRetainingCapacity();
        _ = try visited.mark(item.coord);
        try queue.append(gpa, item.coord);

        while (queue.pop()) |v| {
            try comp.voxels.append(gpa, v);
            if (anchor.isAnchor(v)) comp.anchored = true;
            for (Body.neighbours) |n| {
                const w = v.add(n);
                if (!grid.isSolid(w)) continue;
                if (try visited.mark(w)) try queue.append(gpa, w);
            }
        }

        profile.count(.components, 1);
        try out.components.append(gpa, comp);
    }
    return out;
}

/// Anchors nothing: every component is free to fall. Useful for debris, which
/// is already dynamic and has nothing to hold on to.
pub const NoAnchor = struct {
    pub fn isAnchor(_: NoAnchor, _: IVec3) bool {
        return false;
    }
};

/// Anchors any voxel at or below a given lattice height. The demo room is
/// anchored to its own base this way; a real scene would anchor to whatever the
/// level marks as foundation.
pub const BelowHeight = struct {
    y: i32,

    pub fn isAnchor(self: BelowHeight, v: IVec3) bool {
        return v.y <= self.y;
    }
};

const testing = std.testing;
const edit = @import("edit.zig");

test "an intact block is one anchored component" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    _ = try edit.fillBox(testing.allocator, &b, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), 1);

    var l = try label(testing.allocator, &b.grid, BelowHeight{ .y = 0 });
    defer l.deinit(testing.allocator);

    try testing.expect(l.isIntact());
    try testing.expectEqual(@as(usize, 1), l.components.items.len);
    try testing.expectEqual(@as(u32, 216), l.components.items[0].size());
    try testing.expect(l.components.items[0].anchored);
    try testing.expectEqual(@as(u32, 0), l.unanchoredCount());
}

test "cutting a block in two produces one anchored and one floating piece" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    // A 5-wide column, 10 tall. Remove the slice at y == 5 to sever it.
    _ = try edit.fillBox(testing.allocator, &b, IVec3.init(0, 0, 0), IVec3.init(4, 9, 4), 1);
    _ = try edit.fillBox(testing.allocator, &b, IVec3.init(0, 5, 0), IVec3.init(4, 5, 4), 0);

    var l = try label(testing.allocator, &b.grid, BelowHeight{ .y = 0 });
    defer l.deinit(testing.allocator);

    try testing.expect(!l.isIntact());
    try testing.expectEqual(@as(usize, 2), l.components.items.len);
    try testing.expectEqual(@as(u32, 1), l.unanchoredCount());

    const anchored_idx = l.largestAnchored().?;
    const anchored = l.components.items[anchored_idx];
    // The bottom five layers stay put; the top four fall.
    try testing.expectEqual(@as(u32, 5 * 5 * 5), anchored.size());

    const floating = l.components.items[1 - anchored_idx];
    try testing.expect(!floating.anchored);
    try testing.expectEqual(@as(u32, 5 * 5 * 4), floating.size());
}

test "connectivity is 6-connected, not 26-connected" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    // Two voxels touching only at a corner must not count as connected.
    _ = try b.grid.set(testing.allocator, IVec3.init(0, 0, 0), 1);
    _ = try b.grid.set(testing.allocator, IVec3.init(1, 1, 1), 1);

    var l = try label(testing.allocator, &b.grid, NoAnchor{});
    defer l.deinit(testing.allocator);
    try testing.expectEqual(@as(usize, 2), l.components.items.len);
}

test "components span chunk boundaries" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    // A bar crossing several chunks, including through negative coordinates.
    _ = try edit.fillBox(testing.allocator, &b, IVec3.init(-40, 0, 0), IVec3.init(40, 0, 0), 1);

    var l = try label(testing.allocator, &b.grid, NoAnchor{});
    defer l.deinit(testing.allocator);

    try testing.expectEqual(@as(usize, 1), l.components.items.len);
    try testing.expectEqual(@as(u32, 81), l.components.items[0].size());
    try testing.expect(b.grid.chunkCount() > 1);
}

test "every solid voxel lands in exactly one component" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    var rng = std.Random.DefaultPrng.init(0x51de);
    const r = rng.random();
    var i: usize = 0;
    while (i < 4000) : (i += 1) {
        _ = try b.grid.set(testing.allocator, IVec3.init(
            r.intRangeLessThan(i32, -20, 20),
            r.intRangeLessThan(i32, -20, 20),
            r.intRangeLessThan(i32, -20, 20),
        ), 1);
    }

    var l = try label(testing.allocator, &b.grid, NoAnchor{});
    defer l.deinit(testing.allocator);

    var seen: std.AutoHashMapUnmanaged(IVec3, void) = .empty;
    defer seen.deinit(testing.allocator);

    var total: u64 = 0;
    for (l.components.items) |c| {
        for (c.voxels.items) |v| {
            try testing.expect(!seen.contains(v));
            try seen.put(testing.allocator, v, {});
            try testing.expect(b.grid.isSolid(v));
            total += 1;
        }
    }
    try testing.expectEqual(b.grid.solid, total);
}

test "an empty grid labels to nothing" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    var l = try label(testing.allocator, &b.grid, NoAnchor{});
    defer l.deinit(testing.allocator);
    try testing.expectEqual(@as(usize, 0), l.components.items.len);
    try testing.expect(l.largestAnchored() == null);
}
