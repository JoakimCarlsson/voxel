//! Converts a body's voxels into a list of quads.
//!
//! Emits one quad per maximal rectangle of coplanar, same-material voxel faces
//! that are exposed to air. Interior and occluded faces are not emitted.
//!
//! # Algorithm
//!
//! Per chunk, per face direction, per slice along that axis:
//!
//!   1. build a bitmask of visible faces, one machine word per row;
//!   2. take the longest run of set bits with a matching material;
//!   3. extend that run across following rows while they all contain it;
//!   4. clear the covered bits and repeat.
//!
//! Steps 1 and 3 are bitwise over `Chunk.Row`, so a row of 32 faces is handled
//! in a few instructions.
//!
//! # Guarantees
//!
//! Every visible face is covered by exactly one quad; quads never overlap and
//! never cover a face that is hidden or absent. Quads never span chunk
//! boundaries, so a surface crossing one is split. Face culling *does* consider
//! neighbouring chunks, so a boundary face between two solid chunks is correctly
//! omitted.
//!
//! Output order is unspecified.
//!
//! # Coordinates
//!
//! `Quad.origin` is a voxel coordinate; `corners` converts a quad to local-space
//! metres, wound counter-clockwise seen from outside.
const std = @import("std");
const config = @import("../config.zig");
const math = @import("../math.zig");
const Body = @import("../voxel/Body.zig");
const profile = @import("../core/profile.zig");
const Chunk = @import("../voxel/Chunk.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;
const Row = Chunk.Row;

/// A rectangle of merged, coplanar voxel faces.
pub const Quad = struct {
    /// Voxel coordinate of the quad's minimum corner.
    origin: IVec3,
    /// Extent along the face's first in-plane axis, in voxels. Always >= 1.
    du: u16,
    /// Extent along the face's second in-plane axis, in voxels. Always >= 1.
    dv: u16,
    /// Which of the six faces this is: an index into `Body.neighbours`.
    face: u8,
    /// Material index shared by every voxel the quad covers.
    mat: u8,

    pub fn area(q: Quad) u32 {
        return @as(u32, q.du) * @as(u32, q.dv);
    }
};

pub const Stats = struct {
    /// Quads emitted.
    quads: u32 = 0,
    /// Individual voxel faces those quads cover. Divided by `quads` this is the
    /// merge ratio; 1.0 means no merging happened at all.
    faces: u32 = 0,

    pub fn mergeRatio(s: Stats) f32 {
        if (s.quads == 0) return 0;
        return @as(f32, @floatFromInt(s.faces)) / @as(f32, @floatFromInt(s.quads));
    }
};

pub const Mesh = struct {
    quads: std.ArrayList(Quad) = .empty,
    stats: Stats = .{},

    pub fn deinit(self: *Mesh, gpa: std.mem.Allocator) void {
        self.quads.deinit(gpa);
        self.* = undefined;
    }

    pub fn clear(self: *Mesh) void {
        self.quads.clearRetainingCapacity();
        self.stats = .{};
    }
};

/// Axis a face is perpendicular to: 0 for x, 1 for y, 2 for z.
inline fn faceAxis(face: u8) u8 {
    return face / 2;
}

/// Whether a face points along the positive axis direction.
inline fn facePositive(face: u8) bool {
    return face & 1 == 1;
}

/// Build a voxel coordinate from a position along `axis` and the two in-plane
/// coordinates.
///
/// The in-plane axes are the other two, in ascending order: for axis x they are
/// (y, z), for y they are (x, z), for z they are (x, y).
inline fn compose(axis: u8, slice: i32, u: i32, v: i32) IVec3 {
    return switch (axis) {
        0 => IVec3.init(slice, u, v),
        1 => IVec3.init(u, slice, v),
        2 => IVec3.init(u, v, slice),
        else => unreachable,
    };
}

/// A mask of `w` consecutive set bits starting at bit `start`.
///
/// Handles `w == Chunk.dim`, where a naive shift would overflow.
inline fn runMask(start: u32, w: u32) Row {
    if (w >= Chunk.dim) return Chunk.row_ones;
    const ones: u64 = (@as(u64, 1) << @intCast(w)) - 1;
    return @truncate(ones << @intCast(start));
}

fn meshChunkFace(
    gpa: std.mem.Allocator,
    body: *const Body,
    chunk_origin: IVec3,
    chunk: Chunk.Ptr,
    face: u8,
    out: *Mesh,
) !void {
    const axis = faceAxis(face);
    const n = Body.neighbours[face];

    var slice: i32 = 0;
    while (slice < Chunk.dim) : (slice += 1) {
        // Step 1: visible-face mask for this slice, one word per v row.
        var mask: [Chunk.dim]Row = @splat(0);
        var mats: [Chunk.dim][Chunk.dim]u8 = @splat(@splat(0));
        var any = false;

        var v: i32 = 0;
        while (v < Chunk.dim) : (v += 1) {
            var row: Row = 0;
            var u: i32 = 0;
            while (u < Chunk.dim) : (u += 1) {
                const local = compose(axis, slice, u, v);
                if (!chunk.isSolid(local)) continue;
                const world = chunk_origin.add(local);
                // The neighbour lookup goes through the whole grid, not the
                // chunk, so faces on a chunk boundary are culled correctly
                // against the adjacent chunk instead of being drawn twice.
                if (body.grid.isSolid(world.add(n))) continue;
                row |= @as(Row, 1) << @intCast(u);
                mats[@intCast(v)][@intCast(u)] = chunk.get(local);
            }
            mask[@intCast(v)] = row;
            if (row != 0) any = true;
        }
        if (!any) continue;

        // Steps 2 and 3: horizontal runs, then extend downwards.
        var vi: usize = 0;
        while (vi < Chunk.dim) : (vi += 1) {
            while (mask[vi] != 0) {
                const ustart: u32 = @ctz(mask[vi]);
                const mat = mats[vi][ustart];

                var w: u32 = 0;
                while (ustart + w < Chunk.dim) : (w += 1) {
                    const bit = @as(Row, 1) << @intCast(ustart + w);
                    if (mask[vi] & bit == 0) break;
                    if (mats[vi][ustart + w] != mat) break;
                }

                const run = runMask(ustart, w);

                var h: usize = 1;
                grow: while (vi + h < Chunk.dim) {
                    if (mask[vi + h] & run != run) break :grow;
                    for (0..w) |k| {
                        if (mats[vi + h][ustart + k] != mat) break :grow;
                    }
                    h += 1;
                }

                for (0..h) |k| mask[vi + k] &= ~run;

                try out.quads.append(gpa, .{
                    .origin = chunk_origin.add(compose(axis, slice, @intCast(ustart), @intCast(vi))),
                    .du = @intCast(w),
                    .dv = @intCast(h),
                    .face = face,
                    .mat = mat,
                });
                out.stats.quads += 1;
                out.stats.faces += @intCast(w * h);
            }
        }
    }
}

/// Mesh every chunk of `body` into `out`.
///
/// `out` is cleared first and its capacity retained, so repeated calls on the
/// same mesh do not reallocate in the steady state.
///
/// Errors: `error.OutOfMemory`.
///
/// Complexity: O(chunks * 6 * dim^3) occupancy tests in the worst case, far less
/// in practice since empty rows are skipped whole.
pub fn build(gpa: std.mem.Allocator, body: *const Body, out: *Mesh) !void {
    const zone = profile.begin(.mesh);
    defer zone.end();

    out.clear();
    var it = body.grid.chunks.iterator();
    while (it.next()) |e| {
        const origin = Chunk.chunkOrigin(e.key_ptr.*);
        const chunk = e.value_ptr.*;
        if (chunk.isEmpty()) continue;
        for (0..6) |face| {
            try meshChunkFace(gpa, body, origin, chunk, @intCast(face), out);
        }
    }
    recordMeshStats(out);
}

/// Records the mesher's output in the profile counters.
fn recordMeshStats(out: *const Mesh) void {
    profile.count(.mesh_quads, out.stats.quads);
    profile.count(.mesh_faces, out.stats.faces);
}

/// The quad's four corners in the body's local space, in metres.
///
/// Wound counter-clockwise as seen from outside the surface, so a renderer can
/// back-face cull without consulting the normal. Use `Body.localToWorld` to put
/// them in world space.
pub fn corners(q: Quad) [4]Vec3 {
    const s = config.voxel_size;
    const axis = faceAxis(q.face);
    const positive = facePositive(q.face);

    // The face plane sits on the far side of the voxel for +axis faces.
    const slice_i: i32 = switch (axis) {
        0 => q.origin.x,
        1 => q.origin.y,
        2 => q.origin.z,
        else => unreachable,
    } + if (positive) @as(i32, 1) else @as(i32, 0);

    const ua: i32 = switch (axis) {
        0 => q.origin.y,
        1 => q.origin.x,
        2 => q.origin.x,
        else => unreachable,
    };
    const va: i32 = switch (axis) {
        0 => q.origin.z,
        1 => q.origin.z,
        2 => q.origin.y,
        else => unreachable,
    };

    const ub = ua + @as(i32, @intCast(q.du));
    const vb = va + @as(i32, @intCast(q.dv));

    const p = [4]IVec3{
        compose(axis, slice_i, ua, va),
        compose(axis, slice_i, ub, va),
        compose(axis, slice_i, ub, vb),
        compose(axis, slice_i, ua, vb),
    };

    var out: [4]Vec3 = undefined;
    for (p, 0..) |c, i| out[i] = c.toVec3().scale(s);

    // Wind counter-clockwise as seen from outside. The in-plane pair (u, v) is
    // right-handed for the x and z axes (y x z = +x, x x y = +z) but
    // left-handed for y (x x z = -y), so the y axis flips the other way.
    const flip = if (axis == 1) positive else !positive;
    if (flip) {
        const t = out[1];
        out[1] = out[3];
        out[3] = t;
    }
    return out;
}

/// Unit outward normal of a quad, in the body's local space.
pub fn normal(q: Quad) Vec3 {
    return Body.neighbours[q.face].toVec3();
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const edit = @import("../voxel/edit.zig");
const material = @import("../voxel/material.zig");

const Fix = struct {
    pool: Chunk.Pool = .empty,
    body: Body = undefined,
    mesh: Mesh = .{},
    gpa: std.mem.Allocator,

    fn make(gpa: std.mem.Allocator) !*Fix {
        const f = try gpa.create(Fix);
        f.* = .{ .gpa = gpa };
        f.body = Body.init(&f.pool, .static);
        return f;
    }

    fn destroy(f: *Fix) void {
        f.body.deinit(f.gpa);
        f.mesh.deinit(f.gpa);
        f.pool.deinit(f.gpa);
        f.gpa.destroy(f);
    }

    fn box(f: *Fix, lo: IVec3, hi: IVec3, mat: u8) !void {
        _ = try edit.fillBox(f.gpa, &f.body, lo, hi, mat);
        try f.body.refresh(f.gpa);
    }

    fn mesh_it(f: *Fix) !void {
        try build(f.gpa, &f.body, &f.mesh);
    }
};

test "a single voxel meshes to exactly six quads" {
    const f = try Fix.make(testing.allocator);
    defer f.destroy();

    try f.box(IVec3.zero, IVec3.zero, material.concrete);
    try f.mesh_it();

    try testing.expectEqual(@as(u32, 6), f.mesh.stats.quads);
    try testing.expectEqual(@as(u32, 6), f.mesh.stats.faces);
    for (f.mesh.quads.items) |q| {
        try testing.expectEqual(@as(u16, 1), q.du);
        try testing.expectEqual(@as(u16, 1), q.dv);
    }
}

test "a flat slab merges each side into one quad" {
    const f = try Fix.make(testing.allocator);
    defer f.destroy();

    // 8x1x8 slab, entirely inside one chunk.
    try f.box(IVec3.init(0, 0, 0), IVec3.init(7, 0, 7), material.concrete);
    try f.mesh_it();

    // Top and bottom become one 8x8 quad each; the four sides become one
    // 8x1 quad each. Naive meshing would emit 8*8*2 + 8*4 = 160 faces.
    try testing.expectEqual(@as(u32, 6), f.mesh.stats.quads);
    try testing.expectEqual(@as(u32, 64 * 2 + 8 * 4), f.mesh.stats.faces);
    try testing.expect(f.mesh.stats.mergeRatio() > 20);
}

test "interior faces are culled" {
    const f = try Fix.make(testing.allocator);
    defer f.destroy();

    // A solid 10-cube: only the outer shell may produce faces.
    try f.box(IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), material.concrete);
    try f.mesh_it();

    try testing.expectEqual(@as(u32, 6 * 100), f.mesh.stats.faces);
    try testing.expectEqual(@as(u32, 6), f.mesh.stats.quads);
}

test "quads never overlap and cover every visible face exactly once" {
    const f = try Fix.make(testing.allocator);
    defer f.destroy();

    var rng = std.Random.DefaultPrng.init(0x9e3779b9);
    const r = rng.random();
    var i: usize = 0;
    while (i < 2500) : (i += 1) {
        _ = try f.body.grid.set(f.gpa, IVec3.init(
            r.intRangeLessThan(i32, -20, 20),
            r.intRangeLessThan(i32, -20, 20),
            r.intRangeLessThan(i32, -20, 20),
        ), r.intRangeAtMost(u8, 1, 2));
    }
    try f.body.refresh(f.gpa);
    try f.mesh_it();

    // Count visible faces directly, the slow obvious way.
    var expected: u32 = 0;
    var it = f.body.grid.solidIterator();
    while (it.next()) |item| {
        for (Body.neighbours) |n| {
            if (!f.body.grid.isSolid(item.coord.add(n))) expected += 1;
        }
    }
    try testing.expectEqual(expected, f.mesh.stats.faces);

    // And check no face is claimed twice.
    const Key = struct { v: IVec3, face: u8 };
    var seen: std.AutoHashMapUnmanaged(Key, void) = .empty;
    defer seen.deinit(f.gpa);

    for (f.mesh.quads.items) |q| {
        const axis = faceAxis(q.face);
        for (0..q.dv) |dv| {
            for (0..q.du) |du| {
                const base = switch (axis) {
                    0 => IVec3.init(0, @intCast(du), @intCast(dv)),
                    1 => IVec3.init(@intCast(du), 0, @intCast(dv)),
                    2 => IVec3.init(@intCast(du), @intCast(dv), 0),
                    else => unreachable,
                };
                const v = q.origin.add(base);
                try testing.expect(f.body.grid.isSolid(v));
                const key = Key{ .v = v, .face = q.face };
                try testing.expect(!seen.contains(key));
                try seen.put(f.gpa, key, {});
            }
        }
    }
    try testing.expectEqual(expected, @as(u32, @intCast(seen.count())));
}

test "different materials do not merge into one quad" {
    const f = try Fix.make(testing.allocator);
    defer f.destroy();

    try f.box(IVec3.init(0, 0, 0), IVec3.init(3, 0, 0), material.concrete);
    try f.box(IVec3.init(4, 0, 0), IVec3.init(7, 0, 0), material.wood);
    try f.mesh_it();

    // Every quad is single-material, so the top face cannot be one 8x1 quad.
    var top: u32 = 0;
    for (f.mesh.quads.items) |q| {
        if (q.face == 3) top += 1;
    }
    try testing.expectEqual(@as(u32, 2), top);
}

test "faces on a chunk boundary are not drawn twice" {
    const f = try Fix.make(testing.allocator);
    defer f.destroy();

    // A bar straddling the chunk boundary at x == 32.
    try f.box(IVec3.init(28, 0, 0), IVec3.init(36, 0, 0), material.concrete);
    try f.mesh_it();

    var expected: u32 = 0;
    var it = f.body.grid.solidIterator();
    while (it.next()) |item| {
        for (Body.neighbours) |n| {
            if (!f.body.grid.isSolid(item.coord.add(n))) expected += 1;
        }
    }
    try testing.expect(f.body.grid.chunkCount() > 1);
    try testing.expectEqual(expected, f.mesh.stats.faces);
}

test "quad corners lie on the voxel face and match the normal" {
    const f = try Fix.make(testing.allocator);
    defer f.destroy();

    try f.box(IVec3.zero, IVec3.zero, material.concrete);
    try f.mesh_it();

    const s = config.voxel_size;
    for (f.mesh.quads.items) |q| {
        const c = corners(q);
        const n = normal(q);

        // All four corners share the coordinate along the face axis, and it is
        // the near or far side of the voxel depending on the direction.
        const axis = faceAxis(q.face);
        const expected: f32 = if (facePositive(q.face)) s else 0;
        for (c) |p| {
            const along = switch (axis) {
                0 => p.x,
                1 => p.y,
                2 => p.z,
                else => unreachable,
            };
            try testing.expectApproxEqAbs(expected, along, 1e-6);
        }

        // Winding: the cross product of two edges must point along the normal.
        const e0 = c[1].sub(c[0]);
        const e1 = c[3].sub(c[0]);
        try testing.expect(e0.cross(e1).normalize().dot(n) > 0.99);
    }
}

test "an empty body meshes to nothing" {
    const f = try Fix.make(testing.allocator);
    defer f.destroy();

    try f.mesh_it();
    try testing.expectEqual(@as(u32, 0), f.mesh.stats.quads);
}
