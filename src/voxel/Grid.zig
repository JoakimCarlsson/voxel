//! A sparse voxel volume: a hash map of chunk coordinate to chunk, with all
//! chunks drawn from a shared pool.
//!
//! This is the storage for one body. Sparsity lives in which chunks exist, not
//! in a tree, so a voxel write is a hash lookup and an array store rather than
//! a pointer chase down an octree that then has to be restructured. Destruction
//! rewrites voxels constantly, which is what makes that the right trade.
const std = @import("std");
const math = @import("../math.zig");
const Chunk = @import("Chunk.zig");
const profile = @import("../core/profile.zig");
const IVec3 = math.IVec3;

const Grid = @This();

pub const ChunkMap = std.AutoHashMapUnmanaged(IVec3, Chunk.Ptr);

pool: *Chunk.Pool,
chunks: ChunkMap = .empty,
/// Total solid voxels across all chunks.
solid: u64 = 0,

pub fn init(pool: *Chunk.Pool) Grid {
    return .{ .pool = pool };
}

/// Returns every chunk to the pool. The pool itself is owned elsewhere.
pub fn deinit(self: *Grid, gpa: std.mem.Allocator) void {
    var it = self.chunks.valueIterator();
    while (it.next()) |c| self.pool.destroy(c.*);
    self.chunks.deinit(gpa);
    self.* = undefined;
}

pub fn chunkAt(self: *const Grid, coord: IVec3) ?Chunk.Ptr {
    return self.chunks.get(coord);
}

pub fn at(self: *const Grid, v: IVec3) u8 {
    const c = self.chunks.get(Chunk.chunkCoord(v)) orelse return Chunk.air;
    return c.get(Chunk.localCoord(v));
}

pub fn isSolid(self: *const Grid, v: IVec3) bool {
    const c = self.chunks.get(Chunk.chunkCoord(v)) orelse return false;
    return c.isSolid(Chunk.localCoord(v));
}

/// Write a voxel, allocating the containing chunk if needed.
/// Returns true if occupancy changed.
pub fn set(self: *Grid, gpa: std.mem.Allocator, v: IVec3, m: u8) !bool {
    const coord = Chunk.chunkCoord(v);
    if (m == Chunk.air) {
        // Never materialize a chunk just to write air into it.
        return self.clear(v);
    }
    const gop = try self.chunks.getOrPut(gpa, coord);
    if (!gop.found_existing) {
        const c = self.pool.create(gpa) catch |err| {
            _ = self.chunks.remove(coord);
            return err;
        };
        c.* = .zeroed;
        gop.value_ptr.* = c;
    }
    const changed = gop.value_ptr.*.set(Chunk.localCoord(v), m);
    if (changed) self.solid += 1;
    return changed;
}

/// Clear a voxel. Never allocates, so it is safe in the frame loop.
/// Returns true if the voxel was solid.
pub fn clear(self: *Grid, v: IVec3) bool {
    const coord = Chunk.chunkCoord(v);
    const chunk = self.chunks.get(coord) orelse return false;
    if (!chunk.clear(Chunk.localCoord(v))) return false;
    self.solid -= 1;
    if (chunk.isEmpty()) {
        self.pool.destroy(chunk);
        _ = self.chunks.remove(coord);
    }
    return true;
}

pub fn isEmpty(self: *const Grid) bool {
    return self.solid == 0;
}

pub fn chunkCount(self: *const Grid) u32 {
    return self.chunks.count();
}

pub const Bounds = struct {
    /// Inclusive minimum solid voxel coordinate.
    min: IVec3,
    /// Inclusive maximum solid voxel coordinate.
    max: IVec3,

    pub fn size(b: Bounds) IVec3 {
        return .{
            .x = b.max.x - b.min.x + 1,
            .y = b.max.y - b.min.y + 1,
            .z = b.max.z - b.min.z + 1,
        };
    }
};

/// Tight AABB of solid voxels, or null when empty. Reads the occupancy bitsets
/// rather than the material grid, so it touches 32x less memory.
pub fn bounds(self: *const Grid) ?Bounds {
    // This walks every chunk's whole occupancy bitset. Fine once per frame,
    // ruinous per ray, so it is counted: `grid_rows_scanned_per_ray` in the
    // profile report is 0 when nothing is calling it from a hot loop.
    profile.countFine(.grid_bounds_scans, 1);
    profile.countFine(.grid_rows_scanned, @as(u64, self.chunks.count()) * Chunk.row_count);

    var lo = IVec3.init(std.math.maxInt(i32), std.math.maxInt(i32), std.math.maxInt(i32));
    var hi = IVec3.init(std.math.minInt(i32), std.math.minInt(i32), std.math.minInt(i32));
    var any = false;

    var it = self.chunks.iterator();
    while (it.next()) |e| {
        const chunk = e.value_ptr.*;
        if (chunk.isEmpty()) continue;
        const origin = Chunk.chunkOrigin(e.key_ptr.*);
        var z: u32 = 0;
        while (z < Chunk.dim) : (z += 1) {
            var y: u32 = 0;
            while (y < Chunk.dim) : (y += 1) {
                const row = chunk.rows[Chunk.rowIndex(y, z)];
                if (row == 0) continue;
                any = true;
                const first: i32 = @intCast(@ctz(row));
                const last: i32 = @intCast(@bitSizeOf(Chunk.Row) - 1 - @clz(row));
                const wy = origin.y + @as(i32, @intCast(y));
                const wz = origin.z + @as(i32, @intCast(z));
                lo = lo.min(IVec3.init(origin.x + first, wy, wz));
                hi = hi.max(IVec3.init(origin.x + last, wy, wz));
            }
        }
    }
    if (!any) return null;
    return .{ .min = lo, .max = hi };
}

/// Move a chunk in wholesale, taking ownership of it. Lets the collapse pass
/// hand a component's chunks to a new body without copying voxel data.
pub fn adoptChunk(self: *Grid, gpa: std.mem.Allocator, coord: IVec3, chunk: Chunk.Ptr) !void {
    std.debug.assert(self.chunks.get(coord) == null);
    try self.chunks.put(gpa, coord, chunk);
    self.solid += chunk.solid;
}

/// Ensure a chunk exists and return it, for bulk writes that will call
/// `Chunk.rebuildOccupancy` and then `resync` afterwards.
pub fn chunkAtAlloc(self: *Grid, gpa: std.mem.Allocator, coord: IVec3) !Chunk.Ptr {
    const gop = try self.chunks.getOrPut(gpa, coord);
    if (!gop.found_existing) {
        const c = self.pool.create(gpa) catch |err| {
            _ = self.chunks.remove(coord);
            return err;
        };
        c.* = .zeroed;
        gop.value_ptr.* = c;
    }
    return gop.value_ptr.*;
}

/// Recompute `solid` from the chunks, dropping any that emptied. Call after
/// bulk writes that bypassed `set`/`clear`.
pub fn resync(self: *Grid, gpa: std.mem.Allocator) !void {
    var dead: std.ArrayList(IVec3) = .empty;
    defer dead.deinit(gpa);

    self.solid = 0;
    var it = self.chunks.iterator();
    while (it.next()) |e| {
        const chunk = e.value_ptr.*;
        if (chunk.isEmpty()) {
            try dead.append(gpa, e.key_ptr.*);
        } else {
            self.solid += chunk.solid;
        }
    }
    for (dead.items) |coord| {
        if (self.chunks.fetchRemove(coord)) |kv| self.pool.destroy(kv.value);
    }
}

/// Iterates every solid voxel. Walks the occupancy bitsets and pops set bits
/// with `@ctz`, so empty space costs one branch per 32 voxels rather than one
/// per voxel. Mass properties, surface extraction, connectivity and meshing all
/// go through this.
pub const SolidIterator = struct {
    grid: *const Grid,
    map_it: ChunkMap.Iterator,
    chunk: ?Chunk.Ptr = null,
    origin: IVec3 = .zero,
    row: u32 = 0,
    bits: Chunk.Row = 0,

    pub const Item = struct { coord: IVec3, mat: u8 };

    pub fn next(it: *SolidIterator) ?Item {
        while (true) {
            if (it.bits != 0) {
                const x: u32 = @ctz(it.bits);
                it.bits &= it.bits - 1; // clear lowest set bit
                const y = it.row & (Chunk.dim - 1);
                const z = it.row >> Chunk.dim_shift;
                const local = IVec3.init(@intCast(x), @intCast(y), @intCast(z));
                return .{
                    .coord = it.origin.add(local),
                    .mat = it.chunk.?.mat[Chunk.voxelIndex(x, y, z)],
                };
            }
            if (it.chunk) |c| {
                if (it.row + 1 < Chunk.row_count) {
                    it.row += 1;
                    it.bits = c.rows[it.row];
                    continue;
                }
            }
            const e = it.map_it.next() orelse return null;
            it.chunk = e.value_ptr.*;
            it.origin = Chunk.chunkOrigin(e.key_ptr.*);
            it.row = 0;
            it.bits = e.value_ptr.*.rows[0];
        }
    }
};

pub fn solidIterator(self: *const Grid) SolidIterator {
    return .{ .grid = self, .map_it = self.chunks.iterator() };
}

const testing = std.testing;

test "grid set and read across chunk boundaries" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var g = Grid.init(&pool);
    defer g.deinit(testing.allocator);

    const points = [_]IVec3{
        IVec3.init(0, 0, 0),
        IVec3.init(31, 31, 31),
        IVec3.init(32, 0, 0),
        IVec3.init(-1, -1, -1),
        IVec3.init(-33, 70, 5),
    };
    for (points, 0..) |p, i| {
        try testing.expect(try g.set(testing.allocator, p, @intCast(i + 1)));
    }
    for (points, 0..) |p, i| {
        try testing.expectEqual(@as(u8, @intCast(i + 1)), g.at(p));
        try testing.expect(g.isSolid(p));
    }
    try testing.expectEqual(@as(u64, points.len), g.solid);
    // (0,0,0) and (31,31,31) share a chunk; the rest are each their own.
    try testing.expectEqual(@as(u32, 4), g.chunkCount());

    try testing.expectEqual(@as(u8, 0), g.at(IVec3.init(5, 5, 5)));
    try testing.expect(!g.isSolid(IVec3.init(1000, 1000, 1000)));
}

test "clearing the last voxel frees the chunk" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var g = Grid.init(&pool);
    defer g.deinit(testing.allocator);

    _ = try g.set(testing.allocator, IVec3.init(100, 100, 100), 1);
    try testing.expectEqual(@as(u32, 1), g.chunkCount());
    try testing.expect(g.clear(IVec3.init(100, 100, 100)));
    try testing.expectEqual(@as(u32, 0), g.chunkCount());
    try testing.expectEqual(@as(u64, 0), g.solid);
    // Clearing again is a no-op, not an error.
    try testing.expect(!g.clear(IVec3.init(100, 100, 100)));
}

test "writing air never materializes a chunk" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var g = Grid.init(&pool);
    defer g.deinit(testing.allocator);

    try testing.expect(!try g.set(testing.allocator, IVec3.init(7, 7, 7), 0));
    try testing.expectEqual(@as(u32, 0), g.chunkCount());
}

test "bounds is tight and handles negatives" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var g = Grid.init(&pool);
    defer g.deinit(testing.allocator);

    try testing.expect(g.bounds() == null);

    _ = try g.set(testing.allocator, IVec3.init(-5, 2, 40), 1);
    _ = try g.set(testing.allocator, IVec3.init(9, -20, 3), 1);

    const b = g.bounds().?;
    try testing.expect(b.min.eql(IVec3.init(-5, -20, 3)));
    try testing.expect(b.max.eql(IVec3.init(9, 2, 40)));
    try testing.expect(b.size().eql(IVec3.init(15, 23, 38)));
}

test "solid count survives a bulk write plus resync" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var g = Grid.init(&pool);
    defer g.deinit(testing.allocator);

    const c = try g.chunkAtAlloc(testing.allocator, IVec3.zero);
    @memset(c.mat[0..100], 3);
    c.rebuildOccupancy();
    try g.resync(testing.allocator);
    try testing.expectEqual(@as(u64, 100), g.solid);
    try testing.expectEqual(@as(u32, 100), c.solid);
}

test "solid iterator visits every solid voxel exactly once" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var g = Grid.init(&pool);
    defer g.deinit(testing.allocator);

    var expected: std.AutoHashMapUnmanaged(IVec3, u8) = .empty;
    defer expected.deinit(testing.allocator);

    var rng = std.Random.DefaultPrng.init(0xabcdef);
    const r = rng.random();
    var i: usize = 0;
    while (i < 3000) : (i += 1) {
        const v = IVec3.init(
            r.intRangeLessThan(i32, -40, 40),
            r.intRangeLessThan(i32, -40, 40),
            r.intRangeLessThan(i32, -40, 40),
        );
        const m = r.intRangeAtMost(u8, 1, 200);
        _ = try g.set(testing.allocator, v, m);
        try expected.put(testing.allocator, v, m);
    }

    var seen: std.AutoHashMapUnmanaged(IVec3, void) = .empty;
    defer seen.deinit(testing.allocator);

    var n: u64 = 0;
    var it = g.solidIterator();
    while (it.next()) |item| {
        n += 1;
        try testing.expect(!seen.contains(item.coord));
        try seen.put(testing.allocator, item.coord, {});
        try testing.expectEqual(expected.get(item.coord).?, item.mat);
    }
    try testing.expectEqual(expected.count(), @as(u32, @intCast(n)));
    try testing.expectEqual(g.solid, n);
}

test "solid iterator on an empty grid yields nothing" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var g = Grid.init(&pool);
    defer g.deinit(testing.allocator);

    var it = g.solidIterator();
    try testing.expect(it.next() == null);
}
