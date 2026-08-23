//! A fixed-size dense block of voxels.
//!
//! Holds three views of the same data, all kept consistent by `set`/`clear`:
//!
//!   mat   one material byte per voxel, indexed x + y*dim + z*dim*dim
//!   rows  occupancy bitset, one machine word per (y, z) row, bit x per voxel
//!   mip   coarse occupancy, one bit per `mip_block`-cubed block
//!
//! `mat` answers "which material"; `rows` answers "is anything there" 32 voxels
//! at a time and is what the connectivity, meshing and bounds passes read; `mip`
//! answers the same question 512 voxels at a time, for skipping empty space.
//!
//! All chunks are the same size, so they are allocated from `Pool`, a free list.
//!
//! Coordinates: `set`, `clear`, `get` and `isSolid` take *local* coordinates in
//! `[0, dim)`. Passing a coordinate outside that range is a programming error
//! and will panic in safe builds. Use `chunkCoord`/`localCoord` to split a world
//! voxel coordinate first.
//!
//! `dim` is comptime and must be a power of two. It sets the memory/locality
//! tradeoff: 32 is 32 KB of material per chunk, 16 is 4 KB and localizes
//! post-edit work better at the cost of eight times the chunk bookkeeping.
//!
//! Thread safety: none. A chunk is owned by one `Grid`, and concurrent readers
//! must not overlap a writer.
const std = @import("std");
const math = @import("../math.zig");
const IVec3 = math.IVec3;

const Chunk = @This();

/// Voxels along one edge of a chunk. Must be a power of two.
pub const dim = 32;
/// log2(dim), for shift-based coordinate splitting.
pub const dim_shift = std.math.log2_int(u32, dim);
/// Mask that extracts a local coordinate from a world coordinate.
pub const dim_mask: i32 = dim - 1;
/// Voxels in a chunk.
pub const voxel_count = dim * dim * dim;
/// Entries in `rows`: one per (y, z) pair.
pub const row_count = dim * dim;

/// One row of occupancy bits: `u32` for dim 32, `u64` for dim 64. Bit N is the
/// voxel at local x == N.
pub const Row = std.meta.Int(.unsigned, dim);
/// A fully occupied row.
pub const row_ones: Row = std.math.maxInt(Row);

/// Free list of identically sized chunks. O(1) create and destroy, and no
/// fragmentation, because every item is the same size.
pub const Pool = std.heap.MemoryPool(Chunk);

/// A pool-allocated chunk pointer.
///
/// The pool over-aligns items so a free-list node fits in a vacant slot, so its
/// pointers carry more alignment than a plain `*Chunk` and are not
/// interchangeable with one.
pub const Ptr = *align(Pool.item_alignment.toByteUnits()) Chunk;

/// The empty material. Mirrors `material.air`, duplicated here so `Chunk` does
/// not depend on the material table.
pub const air: u8 = 0;

/// One material index per voxel, at `voxelIndex(x, y, z)`.
mat: [voxel_count]u8,
/// Occupancy bitset, one `Row` per (y, z) at `rowIndex(y, z)`, bit x set when
/// that voxel is solid.
///
/// Redundant with `mat` but maintained eagerly: every hot pass reads occupancy
/// 32 voxels at a time and never needs the material.
rows: [row_count]Row,
/// Solid voxels currently in this chunk. Lets `Grid` drop a chunk as soon as
/// it empties, without scanning it.
solid: u32,
/// Coarse occupancy: bit set means the corresponding `mip_block`-cubed block
/// may contain solid voxels.
///
/// Conservative, not exact. `set` marks a block immediately; `clear` never
/// unmarks one. A stale bit can therefore only over-report occupancy, which
/// costs a traversal some skipping but can never let a ray pass through solid
/// geometry. `rebuildMip` makes it exact.
///
/// Bit layout: `bx + by * mip_dim + bz * mip_dim * mip_dim`.
mip: u64,

pub const zeroed: Chunk = .{
    .mat = @splat(air),
    .rows = @splat(0),
    .solid = 0,
    .mip = 0,
};

/// Edge length of a mip block, in voxels. Must divide `dim`.
pub const mip_block = 8;
/// Mip blocks along one edge of a chunk.
pub const mip_dim = dim / mip_block;

comptime {
    if (mip_dim * mip_dim * mip_dim > 64) {
        @compileError("mip summary must fit in a u64");
    }
}

/// Mask with one bit set: the mip block containing local coordinate `l`.
///
/// Asserts `l` is inside the chunk.
pub inline fn mipBit(l: IVec3) u64 {
    const bx: u6 = @intCast(@divTrunc(l.x, mip_block));
    const by: u6 = @intCast(@divTrunc(l.y, mip_block));
    const bz: u6 = @intCast(@divTrunc(l.z, mip_block));
    return @as(u64, 1) << (bx + by * mip_dim + bz * mip_dim * mip_dim);
}

/// Whether the mip block containing local coordinate `l` may hold solid voxels.
///
/// False guarantees the whole block is empty. True does not guarantee the
/// opposite; see `mip`.
pub inline fn mipOccupied(self: *const Chunk, l: IVec3) bool {
    return self.mip & mipBit(l) != 0;
}

/// Index into `mat` for a local coordinate. Each component must be < `dim`.
pub inline fn voxelIndex(x: u32, y: u32, z: u32) u32 {
    return x | (y << dim_shift) | (z << (dim_shift * 2));
}

/// Index into `rows` for a local (y, z). Both must be < `dim`.
pub inline fn rowIndex(y: u32, z: u32) u32 {
    return y | (z << dim_shift);
}

/// Chunk coordinate containing world voxel coordinate `v`.
///
/// Floors, so negative coordinates map to the chunk below rather than towards
/// zero: voxel -1 is in chunk -1, not chunk 0.
pub inline fn chunkCoord(v: IVec3) IVec3 {
    return .{ .x = v.x >> dim_shift, .y = v.y >> dim_shift, .z = v.z >> dim_shift };
}

/// Offset of world voxel coordinate `v` within its chunk, each component in
/// `[0, dim)`. Correct for negative coordinates.
pub inline fn localCoord(v: IVec3) IVec3 {
    return .{ .x = v.x & dim_mask, .y = v.y & dim_mask, .z = v.z & dim_mask };
}

/// World voxel coordinate of the minimum corner of chunk `c`.
///
/// `chunkOrigin(chunkCoord(v)) + localCoord(v) == v` for any `v`.
pub inline fn chunkOrigin(c: IVec3) IVec3 {
    return .{ .x = c.x << dim_shift, .y = c.y << dim_shift, .z = c.z << dim_shift };
}

/// Material at local coordinate `l`. Asserts `l` is inside the chunk.
pub inline fn get(self: *const Chunk, l: IVec3) u8 {
    return self.mat[voxelIndex(@intCast(l.x), @intCast(l.y), @intCast(l.z))];
}

/// Whether local coordinate `l` holds a solid voxel. Reads `rows`, not `mat`.
///
/// Asserts `l` is inside the chunk.
pub inline fn isSolid(self: *const Chunk, l: IVec3) bool {
    const bit: Row = @as(Row, 1) << @intCast(l.x);
    return self.rows[rowIndex(@intCast(l.y), @intCast(l.z))] & bit != 0;
}

/// Write the material at local coordinate `l`.
///
///   l: local coordinate, each component in `[0, dim)`
///   m: material index; `air` clears the voxel
///
/// Returns true when occupancy changed, that is when a solid voxel became air
/// or air became solid. Changing one solid material to another returns false.
///
/// Keeps `rows`, `solid` and `mip` consistent. `mip` is only ever set, never
/// cleared; see `rebuildMip`.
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
        self.mip |= mipBit(l);
        self.solid += 1;
    } else {
        self.rows[ri] &= ~bit;
        self.solid -= 1;
    }
    return true;
}

/// Clear the voxel at local coordinate `l`. Returns true if it was solid.
pub inline fn clear(self: *Chunk, l: IVec3) bool {
    return self.set(l, air);
}

/// Whether the chunk holds no solid voxels. O(1): reads the `solid` count.
pub fn isEmpty(self: *const Chunk) bool {
    return self.solid == 0;
}

/// Recompute `mip` exactly from `rows`.
///
/// Needed because `clear` never unmarks a mip block, so carving leaves the
/// summary over-reporting. Callers that care about skip efficiency run this
/// after a batch of edits; `Body.refresh` does it for every chunk of a dirty
/// body.
///
/// Complexity: O(row_count), no per-voxel work.
pub fn rebuildMip(self: *Chunk) void {
    var mip: u64 = 0;
    var z: u32 = 0;
    while (z < dim) : (z += 1) {
        var y: u32 = 0;
        while (y < dim) : (y += 1) {
            const row = self.rows[rowIndex(y, z)];
            if (row == 0) continue;
            const by: u6 = @intCast(y / mip_block);
            const bz: u6 = @intCast(z / mip_block);
            var bx: u6 = 0;
            while (bx < mip_dim) : (bx += 1) {
                const mask: Row = blk: {
                    const width = mip_block;
                    const ones: u64 = (@as(u64, 1) << width) - 1;
                    break :blk @truncate(ones << @intCast(@as(u32, bx) * width));
                };
                if (row & mask != 0) {
                    mip |= @as(u64, 1) << (bx + by * mip_dim + bz * mip_dim * mip_dim);
                }
            }
        }
    }
    self.mip = mip;
}

/// Rebuild `rows`, `solid` and `mip` from `mat`.
///
/// Required after writing `mat` directly instead of through `set`, which leaves
/// the derived views stale.
///
/// Complexity: O(voxel_count).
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
    self.rebuildMip();
}

/// Count solid voxels by popcount over `rows`.
///
/// Independent of the maintained `solid` field, so the two can be compared to
/// check consistency. Prefer `solid` in hot paths: this is O(row_count).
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

test "mip marks the blocks that hold voxels" {
    var c: Chunk = .zeroed;
    try std.testing.expectEqual(@as(u64, 0), c.mip);

    _ = c.set(IVec3.init(1, 2, 3), 1);
    try std.testing.expect(c.mipOccupied(IVec3.init(0, 0, 0)));
    try std.testing.expect(c.mipOccupied(IVec3.init(7, 7, 7)));
    // A different block is untouched.
    try std.testing.expect(!c.mipOccupied(IVec3.init(8, 8, 8)));

    _ = c.set(IVec3.init(20, 20, 20), 1);
    try std.testing.expect(c.mipOccupied(IVec3.init(23, 20, 21)));
}

test "mip is conservative on clear until rebuilt" {
    var c: Chunk = .zeroed;
    _ = c.set(IVec3.init(3, 3, 3), 1);
    _ = c.clear(IVec3.init(3, 3, 3));

    // Still marked: clearing must never make the mip claim empty, because a
    // wrong "empty" would let a ray pass through solid voxels.
    try std.testing.expect(c.mipOccupied(IVec3.init(3, 3, 3)));

    c.rebuildMip();
    try std.testing.expect(!c.mipOccupied(IVec3.init(3, 3, 3)));
    try std.testing.expectEqual(@as(u64, 0), c.mip);
}

test "mip never claims empty where a voxel is solid" {
    var c: Chunk = .zeroed;
    var rng = std.Random.DefaultPrng.init(0x1a2b3c);
    const r = rng.random();
    for (0..2000) |_| {
        _ = c.set(IVec3.init(
            r.intRangeLessThan(i32, 0, dim),
            r.intRangeLessThan(i32, 0, dim),
            r.intRangeLessThan(i32, 0, dim),
        ), 1);
    }
    c.rebuildMip();

    var z: i32 = 0;
    while (z < dim) : (z += 1) {
        var y: i32 = 0;
        while (y < dim) : (y += 1) {
            var x: i32 = 0;
            while (x < dim) : (x += 1) {
                const l = IVec3.init(x, y, z);
                if (c.isSolid(l)) try std.testing.expect(c.mipOccupied(l));
            }
        }
    }
}

test "rebuildOccupancy also fixes the mip" {
    var c: Chunk = .zeroed;
    @memset(c.mat[0..10], 5);
    c.rebuildOccupancy();
    try std.testing.expect(c.mip != 0);
    try std.testing.expect(c.mipOccupied(IVec3.init(0, 0, 0)));
}
