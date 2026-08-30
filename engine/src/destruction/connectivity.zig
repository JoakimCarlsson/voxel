//! Connected-component labelling over a voxel grid.
//!
//! `label` partitions a grid's solid voxels into components and marks each one
//! anchored or not, according to a caller-supplied predicate. `World.collapse`
//! uses the result to decide what stays put and what becomes a falling body.
//!
//! Connectivity is 6-connected: voxels sharing a face are connected, voxels
//! meeting only at an edge or corner are not.
//!
//! Every solid voxel appears in exactly one component. Component order and the
//! order of voxels within a component are unspecified.
//!
//! Cost is proportional to the grid's solid voxel count, and the returned
//! labelling holds one `IVec3` per solid voxel, so labelling a large body is not
//! cheap. Callers label only bodies that changed.
const std = @import("std");
const math = @import("core").math;
const Chunk = @import("voxel").Chunk;
const profile = @import("core").profile;
const Grid = @import("voxel").Grid;
const Body = @import("physics").Body;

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

/// Visited set for the flood fill: one bitset per chunk, in the same layout as
/// `Chunk.rows`, allocated lazily as the fill reaches each chunk.
const Visited = struct {
    map: std.AutoHashMapUnmanaged(IVec3, *[Chunk.row_count]Chunk.Row) = .empty,
    gpa: std.mem.Allocator,
    /// Chunk coordinate `cached` belongs to.
    at: IVec3 = .zero,
    /// Bits for `at`. A fill walks a chunk's voxels together, so caching the
    /// last one turns six hash lookups per voxel into almost none.
    cached: ?*[Chunk.row_count]Chunk.Row = null,

    fn deinit(self: *Visited) void {
        var it = self.map.valueIterator();
        while (it.next()) |v| self.gpa.destroy(v.*);
        self.map.deinit(self.gpa);
    }

    fn rowsFor(self: *Visited, coord: IVec3) !*[Chunk.row_count]Chunk.Row {
        if (self.cached) |rows| {
            if (coord.x == self.at.x and coord.y == self.at.y and coord.z == self.at.z) return rows;
        }
        const gop = try self.map.getOrPut(self.gpa, coord);
        if (!gop.found_existing) {
            const rows = try self.gpa.create([Chunk.row_count]Chunk.Row);
            rows.* = @splat(0);
            gop.value_ptr.* = rows;
        }
        self.at = coord;
        self.cached = gop.value_ptr.*;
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

/// Partition `grid` into connected components.
///
///   gpa:    allocator for the returned labelling and the fill's scratch state
///   grid:   grid to label; not modified
///   anchor: any value with a method `isAnchor(IVec3) bool`, resolved at
///           comptime so the test inlines into the fill. See `NoAnchor` and
///           `BelowHeight`.
///
/// Returns a `Labeling` the caller owns and must `deinit`. An empty grid yields
/// zero components.
///
/// Errors: `error.OutOfMemory`; nothing is leaked on failure.
///
/// Complexity: O(solid voxels). Memory: one `IVec3` per solid voxel, plus one
/// bitset per touched chunk.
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

/// Anchor predicate that anchors nothing, so every component is unanchored.
/// Use for bodies that are already dynamic.
pub const NoAnchor = struct {
    pub fn isAnchor(_: NoAnchor, _: IVec3) bool {
        return false;
    }
};

/// Anchor predicate that anchors any voxel at or below lattice height `y`.
///
/// Matches `Body.anchor_below`. A component containing at least one such voxel
/// counts as held up.
pub const BelowHeight = struct {
    y: i32,

    pub fn isAnchor(self: BelowHeight, v: IVec3) bool {
        return v.y <= self.y;
    }
};

const testing = std.testing;
const edit = @import("damage.zig");

test "an intact block is one anchored component" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    _ = try b.fillBox(testing.allocator, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), 1);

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

    _ = try b.fillBox(testing.allocator, IVec3.init(0, 0, 0), IVec3.init(4, 9, 4), 1);
    _ = try b.fillBox(testing.allocator, IVec3.init(0, 5, 0), IVec3.init(4, 5, 4), 0);

    var l = try label(testing.allocator, &b.grid, BelowHeight{ .y = 0 });
    defer l.deinit(testing.allocator);

    try testing.expect(!l.isIntact());
    try testing.expectEqual(@as(usize, 2), l.components.items.len);
    try testing.expectEqual(@as(u32, 1), l.unanchoredCount());

    const anchored_idx = l.largestAnchored().?;
    const anchored = l.components.items[anchored_idx];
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

    _ = try b.fillBox(testing.allocator, IVec3.init(-40, 0, 0), IVec3.init(40, 0, 0), 1);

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
