//! A fixed-size dense block of voxels, plus the occupancy bitset that the
//! connectivity, stress and meshing passes actually run on.
//!
//! Every chunk is the same size, which is what lets them come from a
//! `MemoryPool` free list: destruction allocates and frees chunks constantly
//! and a general purpose allocator would fragment.
//!
//! `dim` is comptime so that trying 16 against 32 is a one-line experiment.
//! 32 is 32 KB of material per chunk, which is L1-sized; 16 is 4 KB and
//! localizes post-edit connectivity work far better, at the cost of 8x the
//! chunk bookkeeping. Measure it once the collapse pass is real.
const std = @import("std");
const math = @import("../math.zig");
const IVec3 = math.IVec3;

const Chunk = @This();

pub const dim = 32;
pub const dim_shift = std.math.log2_int(u32, dim);
pub const dim_mask: i32 = dim - 1;
pub const voxel_count = dim * dim * dim;
pub const row_count = dim * dim;

/// One machine word per row of voxels along x. `u32` for dim 32, `u64` for 64.
pub const Row = std.meta.Int(.unsigned, dim);
pub const row_ones: Row = std.math.maxInt(Row);

/// A pool of identically sized chunks. O(1) alloc/free, no fragmentation.
pub const Pool = std.heap.MemoryPool(Chunk);

/// A pool-allocated chunk pointer. The pool over-aligns items so a free-list
/// node fits in the slot, so pool pointers carry more alignment than `*Chunk`.
pub const Ptr = *align(Pool.item_alignment.toByteUnits()) Chunk;

/// Material id. 0 is always empty; everything else indexes the material table.
pub const air: u8 = 0;

/// Dense material grid, indexed x + y*dim + z*dim*dim.
mat: [voxel_count]u8,
/// Occupancy bitset, one `Row` per (y,z), bit x set when the voxel is solid.
/// Derived from `mat` but maintained eagerly, because every hot pass reads it.
rows: [row_count]Row,
/// Number of solid voxels. Lets `Grid` free chunks the moment they empty.
solid: u32,

pub const zeroed: Chunk = .{
    .mat = @splat(air),
    .rows = @splat(0),
    .solid = 0,
};

pub inline fn voxelIndex(x: u32, y: u32, z: u32) u32 {
    return x | (y << dim_shift) | (z << (dim_shift * 2));
}

pub inline fn rowIndex(y: u32, z: u32) u32 {
    return y | (z << dim_shift);
}

/// Chunk coordinate containing a world voxel coordinate. Arithmetic shift, so
/// this floors correctly for negative coordinates.
pub inline fn chunkCoord(v: IVec3) IVec3 {
    return .{ .x = v.x >> dim_shift, .y = v.y >> dim_shift, .z = v.z >> dim_shift };
}

/// Offset of a world voxel coordinate within its chunk.
pub inline fn localCoord(v: IVec3) IVec3 {
    return .{ .x = v.x & dim_mask, .y = v.y & dim_mask, .z = v.z & dim_mask };
}

/// World voxel coordinate of a chunk's origin.
pub inline fn chunkOrigin(c: IVec3) IVec3 {
    return .{ .x = c.x << dim_shift, .y = c.y << dim_shift, .z = c.z << dim_shift };
}

pub inline fn get(self: *const Chunk, l: IVec3) u8 {
    return self.mat[voxelIndex(@intCast(l.x), @intCast(l.y), @intCast(l.z))];
}

pub inline fn isSolid(self: *const Chunk, l: IVec3) bool {
    const bit: Row = @as(Row, 1) << @intCast(l.x);
    return self.rows[rowIndex(@intCast(l.y), @intCast(l.z))] & bit != 0;
}

/// Set a voxel. Returns true if occupancy changed.
pub fn set(self: *Chunk, l: IVec3, m: u8) bool {
    const x: u32 = @intCast(l.x);
    const y: u32 = @intCast(l.y);
    const z: u32 = @intCast(l.z);
    const vi = voxelIndex(x, y, z);
    const was_solid = self.mat[vi] != air;
    const now_solid = m != air;
    self.mat[vi] = m;
    if (was_solid == now_solid) return false;

    const ri = rowIndex(y, z);
    const bit: Row = @as(Row, 1) << @intCast(x);
    if (now_solid) {
        self.rows[ri] |= bit;
        self.solid += 1;
    } else {
        self.rows[ri] &= ~bit;
        self.solid -= 1;
    }
    return true;
}

pub inline fn clear(self: *Chunk, l: IVec3) bool {
    return self.set(l, air);
}

pub fn isEmpty(self: *const Chunk) bool {
    return self.solid == 0;
}

/// Rebuild `rows` and `solid` from `mat`. Only needed after bulk writes that
/// bypass `set`.
pub fn rebuildOccupancy(self: *Chunk) void {
    self.solid = 0;
    var z: u32 = 0;
    while (z < dim) : (z += 1) {
        var y: u32 = 0;
        while (y < dim) : (y += 1) {
            var row: Row = 0;
            var x: u32 = 0;
            while (x < dim) : (x += 1) {
                if (self.mat[voxelIndex(x, y, z)] != air) {
                    row |= @as(Row, 1) << @intCast(x);
                }
            }
            self.rows[rowIndex(y, z)] = row;
            self.solid += @popCount(row);
        }
    }
}

/// Solid voxel count straight off the bitset. Used to verify `solid` in tests
/// and as the cheap path for fragment size thresholds.
pub fn countSolid(self: *const Chunk) u32 {
    var n: u32 = 0;
    for (self.rows) |row| n += @popCount(row);
    return n;
}

test "chunk dim constants are consistent" {
    try std.testing.expectEqual(@as(u32, 5), dim_shift);
    try std.testing.expectEqual(@as(usize, 32 * 32 * 32), voxel_count);
    try std.testing.expectEqual(@as(usize, 32), @bitSizeOf(Row));
}

test "voxel index is unique over the chunk" {
    var seen = std.mem.zeroes([voxel_count]bool);
    var z: u32 = 0;
    while (z < dim) : (z += 1) {
        var y: u32 = 0;
        while (y < dim) : (y += 1) {
            var x: u32 = 0;
            while (x < dim) : (x += 1) {
                const i = voxelIndex(x, y, z);
                try std.testing.expect(!seen[i]);
                seen[i] = true;
            }
        }
    }
}

test "set and clear keep occupancy and count in sync" {
    var c: Chunk = .zeroed;
    try std.testing.expect(c.isEmpty());

    try std.testing.expect(c.set(IVec3.init(3, 4, 5), 1));
    try std.testing.expect(c.isSolid(IVec3.init(3, 4, 5)));
    try std.testing.expectEqual(@as(u8, 1), c.get(IVec3.init(3, 4, 5)));
    try std.testing.expectEqual(@as(u32, 1), c.solid);

    // Same-occupancy material change reports no occupancy change.
    try std.testing.expect(!c.set(IVec3.init(3, 4, 5), 2));
    try std.testing.expectEqual(@as(u32, 1), c.solid);

    try std.testing.expect(c.clear(IVec3.init(3, 4, 5)));
    try std.testing.expect(!c.isSolid(IVec3.init(3, 4, 5)));
    try std.testing.expectEqual(@as(u32, 0), c.solid);
    try std.testing.expect(!c.clear(IVec3.init(3, 4, 5)));
}

test "rebuildOccupancy matches incremental updates" {
    var a: Chunk = .zeroed;
    var b: Chunk = .zeroed;
    var rng = std.Random.DefaultPrng.init(0xfeed);
    const r = rng.random();

    var i: usize = 0;
    while (i < 4000) : (i += 1) {
        const l = IVec3.init(
            r.intRangeLessThan(i32, 0, dim),
            r.intRangeLessThan(i32, 0, dim),
            r.intRangeLessThan(i32, 0, dim),
        );
        const m: u8 = if (r.boolean()) 1 else air;
        _ = a.set(l, m);
        b.mat[voxelIndex(@intCast(l.x), @intCast(l.y), @intCast(l.z))] = m;
    }
    b.rebuildOccupancy();

    try std.testing.expectEqual(a.solid, b.solid);
    try std.testing.expectEqual(a.solid, a.countSolid());
    try std.testing.expectEqualSlices(Row, &a.rows, &b.rows);
}

test "chunk and local coords floor for negatives" {
    try std.testing.expect(chunkCoord(IVec3.init(-1, 0, 31)).eql(IVec3.init(-1, 0, 0)));
    try std.testing.expect(localCoord(IVec3.init(-1, 0, 31)).eql(IVec3.init(31, 0, 31)));
    try std.testing.expect(chunkCoord(IVec3.init(-32, -33, 32)).eql(IVec3.init(-1, -2, 1)));
    try std.testing.expect(localCoord(IVec3.init(-32, -33, 32)).eql(IVec3.init(0, 31, 0)));

    // origin + local reconstructs the world coordinate
    const v = IVec3.init(-77, 5, 130);
    const rebuilt = chunkOrigin(chunkCoord(v)).add(localCoord(v));
    try std.testing.expect(rebuilt.eql(v));
}
