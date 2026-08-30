//! Which voxels a body can still hold up, and which come away.
//!
//! `connectivity` answers "is this attached"; this answers "and for how far".
//! A voxel of a material with a finite `material.cohesion.span` must sit within
//! that many steps of structure able to carry it, or it is shed as debris.
//! Foliage therefore tears off a cut branch while a stone cantilever of the same
//! reach holds, which topology alone cannot express.
//!
//! # The rule
//!
//! Two passes over the body:
//!
//!   1. The **core** is what holds itself up: anchored voxels, and every
//!      unlimited-span voxel reachable from one through unlimited-span or
//!      anchored voxels. A stone tower on a lawn is core all the way up, so
//!      grass under it limits nothing.
//!   2. Everything else is measured outwards from the core, one step at a time.
//!      A voxel first reached at step `d` is shed when `d` exceeds its own
//!      material's span, and a shed voxel carries nothing further.
//!
//! Only what the walk reaches is ever shed. Everything past the first shed voxel
//! is left where it is, and the relabel that follows in the same collapse finds
//! it cut off and drops it as one fragment -- a leafy branch end falls as a
//! branch end rather than dissolving into single voxels. It is also what keeps a
//! severed crown intact: that crown is no longer reachable from the anchor, so
//! the walk never reaches it and the split has it whole.
//!
//! An unlimited span is never exceeded, so a body of nothing but structural
//! material sheds nothing and behaves exactly as it did before this existed.
//!
//! # What it is not
//!
//! Not a stress model. Nothing here knows what a structure weighs: a span
//! carries a hanging steel beam as readily as a leaf, so a block held on only by
//! foliage still hangs there. See `docs/architecture.md` for the gap this does
//! not close.
//!
//! # When it does nothing
//!
//! Nothing is shed from a body with no anchored voxel: a body in free fall is
//! already falling as one piece, and a fragment that has just come loose must not
//! dissolve. A body whose every material is unlimited is answered by one scan.
//! `material.cohesion.any_limited` compiles the pass out for a table that sets no
//! spans at all.
//!
//! Errors: `error.OutOfMemory`. Complexity: O(solid voxels). Memory: one bit per
//! voxel of each touched chunk, allocated lazily and freed on return.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const math = @import("core").math;
const profile = @import("core").profile;
const Body = @import("physics").Body;
const Chunk = @import("voxel").Chunk;
const Grid = @import("voxel").Grid;
const material = @import("voxel").material;

const IVec3 = math.IVec3;

/// Voxels the pass has already decided, one bit per voxel, in `Chunk.rows`
/// layout and allocated lazily per chunk.
const Marks = struct {
    map: std.AutoHashMapUnmanaged(IVec3, *[Chunk.row_count]Chunk.Row) = .empty,
    gpa: std.mem.Allocator,
    /// Chunk coordinate `cached` belongs to.
    at: IVec3 = .zero,
    /// Bits for `at`, so a walk inside one chunk pays no hash lookups.
    cached: ?*[Chunk.row_count]Chunk.Row = null,

    fn deinit(self: *Marks) void {
        var it = self.map.valueIterator();
        while (it.next()) |v| self.gpa.destroy(v.*);
        self.map.deinit(self.gpa);
    }

    /// The bits for the chunk holding `coord`, allocated zeroed on first touch.
    ///
    /// Caches the last chunk: a flood walks a chunk's voxels together, so this
    /// turns six hash lookups per voxel into almost none.
    fn rowsFor(self: *Marks, coord: IVec3) !*[Chunk.row_count]Chunk.Row {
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

    /// Mark `v`, returning true if it was not already marked.
    fn mark(self: *Marks, v: IVec3) !bool {
        const rows = try self.rowsFor(Chunk.chunkCoord(v));
        const l = Chunk.localCoord(v);
        const bit: Chunk.Row = @as(Chunk.Row, 1) << @intCast(l.x);
        const ri = Chunk.rowIndex(@intCast(l.y), @intCast(l.z));
        if (rows[ri] & bit != 0) return false;
        rows[ri] |= bit;
        return true;
    }
};

/// Whether a voxel of `mat` can carry itself any distance at all.
fn structural(mat: u8) bool {
    return material.cohesion.span(mat) == material.cohesion.unlimited;
}

/// List every voxel of `grid` that its material cannot hold where it is.
///
///   grid:          the body's voxels; not modified
///   anchor_below:  `Body.anchor_below`; voxels at or below it hold themselves
///   out:           cleared, then filled outwards from the core
///
/// Only voxels the walk reaches from the core can be shed. Anything the walk
/// cannot reach -- a piece already cut off, or whatever sat beyond a voxel this
/// pass sheds -- is left alone for the relabel to drop as a fragment.
///
/// Returns with `out` empty when nothing is shed. Two cases cost nothing: a body
/// of nothing but structural material, and one with no anchored voxel. Both are
/// settled by a scan that stops as soon as it has seen one of each, so a body
/// that does have both -- the case that pays for the walk -- stops that scan
/// almost at once.
///
/// Errors: `error.OutOfMemory`.
pub fn unsupported(
    gpa: std.mem.Allocator,
    grid: *const Grid,
    anchor_below: i32,
    out: *std.ArrayList(IVec3),
) !void {
    out.clearRetainingCapacity();
    if (!material.cohesion.any_limited) return;
    if (grid.isEmpty()) return;

    var limited = false;
    var anchored = false;
    var scan = grid.solidIterator();
    while (scan.next()) |item| {
        if (!structural(item.mat)) limited = true;
        if (item.coord.y <= anchor_below) anchored = true;
        if (limited and anchored) break;
    }
    if (!limited or !anchored) return;

    const zone = profile.begin(.cohesion);
    defer zone.end();
    profile.count(.cohesion_voxels, grid.solid);

    var seen: Marks = .{ .gpa = gpa };
    defer seen.deinit();

    var frontier: std.ArrayList(IVec3) = .empty;
    defer frontier.deinit(gpa);
    var next: std.ArrayList(IVec3) = .empty;
    defer next.deinit(gpa);

    try floodCore(gpa, grid, anchor_below, &seen, &frontier);

    var step: u32 = 1;
    while (frontier.items.len > 0 and step <= material.cohesion.max_span) : (step += 1) {
        next.clearRetainingCapacity();
        for (frontier.items) |v| {
            for (Body.neighbours) |n| {
                const w = v.add(n);
                if (!grid.isSolid(w)) continue;
                if (!try seen.mark(w)) continue;
                if (step > material.cohesion.span(grid.at(w))) {
                    try out.append(gpa, w);
                } else {
                    try next.append(gpa, w);
                }
            }
        }
        std.mem.swap(std.ArrayList(IVec3), &frontier, &next);
    }
}

/// Mark and collect the core: every anchored voxel, and every structural voxel
/// reachable from one without leaving structural or anchored voxels.
///
/// Errors: `error.OutOfMemory`.
fn floodCore(
    gpa: std.mem.Allocator,
    grid: *const Grid,
    anchor_below: i32,
    seen: *Marks,
    core: *std.ArrayList(IVec3),
) !void {
    core.clearRetainingCapacity();

    var queue: std.ArrayList(IVec3) = .empty;
    defer queue.deinit(gpa);

    var it = grid.solidIterator();
    while (it.next()) |item| {
        if (item.coord.y > anchor_below) continue;
        if (!try seen.mark(item.coord)) continue;
        try queue.append(gpa, item.coord);
    }

    while (queue.pop()) |v| {
        try core.append(gpa, v);
        for (Body.neighbours) |n| {
            const w = v.add(n);
            if (!grid.isSolid(w)) continue;
            if (!structural(grid.at(w)) and w.y > anchor_below) continue;
            if (!try seen.mark(w)) continue;
            try queue.append(gpa, w);
        }
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const voxel_edit = @import("voxel").edit;

/// Lattice height the cantilever reaches out at, above the anchored course.
const arm_y: i32 = 3;

/// A grid holding a stone post on an anchored footing, with a run of `mat`
/// reaching `len` voxels along +x from the top of the post.
///
/// Anchored at lattice height 0, so the run itself is never anchored and every
/// voxel of it is exactly its own index away from the core.
const Cantilever = struct {
    pool: Chunk.Pool = .empty,
    grid: Grid = undefined,

    fn init(mat: u8, len: i32) !Cantilever {
        var self: Cantilever = .{};
        self.grid = Grid.init(&self.pool);
        _ = try voxel_edit.fillBox(
            testing.allocator,
            &self.grid,
            IVec3.zero,
            IVec3.init(0, arm_y, 0),
            material.stone,
        );
        if (len > 0) {
            _ = try voxel_edit.fillBox(
                testing.allocator,
                &self.grid,
                IVec3.init(1, arm_y, 0),
                IVec3.init(len, arm_y, 0),
                mat,
            );
        }
        return self;
    }

    fn deinit(self: *Cantilever) void {
        self.grid.deinit(testing.allocator);
        self.pool.deinit(testing.allocator);
    }
};

/// Voxels shed from a cantilever of `mat` reaching `len` voxels, anchored at
/// lattice height 0.
fn shedFrom(mat: u8, len: i32) !usize {
    var c = try Cantilever.init(mat, len);
    defer c.deinit();

    var out: std.ArrayList(IVec3) = .empty;
    defer out.deinit(testing.allocator);
    try unsupported(testing.allocator, &c.grid, 0, &out);
    return out.items.len;
}

test "a run of leaves tears where it reaches past its span, and stone does not" {
    const span: i32 = @intCast(material.cohesion.span(material.leaves));

    try testing.expectEqual(@as(usize, 0), try shedFrom(material.leaves, span));
    try testing.expectEqual(@as(usize, 1), try shedFrom(material.leaves, span + 1));
    try testing.expectEqual(@as(usize, 1), try shedFrom(material.leaves, span + 4));

    try testing.expectEqual(@as(usize, 0), try shedFrom(material.stone, span + 40));
}

test "a weaker material tears sooner than a stronger one" {
    const reach: i32 = @intCast(material.cohesion.span(material.sand) + 1);
    try testing.expect(try shedFrom(material.sand, reach) > 0);
    try testing.expectEqual(@as(usize, 0), try shedFrom(material.leaves, reach));
    try testing.expectEqual(@as(usize, 0), try shedFrom(material.cloth, reach));
}

test "a body with no anchor sheds nothing, however far its foliage reaches" {
    var c = try Cantilever.init(material.leaves, 60);
    defer c.deinit();

    var out: std.ArrayList(IVec3) = .empty;
    defer out.deinit(testing.allocator);
    try unsupported(testing.allocator, &c.grid, std.math.minInt(i32), &out);

    try testing.expectEqual(@as(usize, 0), out.items.len);
}

test "structure carries foliage that grass under it does not limit" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    _ = try voxel_edit.fillBox(gpa, &grid, IVec3.zero, IVec3.zero, material.grass);
    _ = try voxel_edit.fillBox(gpa, &grid, IVec3.init(0, 1, 0), IVec3.init(0, 40, 0), material.stone);
    const top = IVec3.init(0, 41, 0);
    _ = try voxel_edit.fillBox(gpa, &grid, top, top, material.leaves);

    var out: std.ArrayList(IVec3) = .empty;
    defer out.deinit(gpa);
    try unsupported(gpa, &grid, 0, &out);

    try testing.expectEqual(@as(usize, 0), out.items.len);
}
