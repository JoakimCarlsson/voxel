//! Moving one body's voxels into another body's lattice, and deciding whether
//! the result would hold together.
//!
//! Two rubble bodies have their own origins and orientations, so absorbing one
//! into the other means re-expressing its voxels in the target's lattice.
//! Resampling goes through `Body.worldToVoxel`, which floors, so the result
//! approximates the source to within one voxel.
//!
//! Where two source voxels land in one target voxel, or one lands on a voxel the
//! target already holds, the material already in the target lattice wins.
//!
//! # Connectivity
//!
//! `connectedToTarget` is the caller's cue to commit or skip: an unconnected
//! merge produces a body the collapse phase splits apart again on the next
//! frame.
//!
//! Errors: `error.OutOfMemory`, only past the largest rubble threshold in the
//! material table.
//!
//! Complexity: O(source voxels), plus O(placed^2 * 6) for the connectivity walk.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const material = @import("voxel").material;
const math = @import("core").math;
const Body = @import("physics").Body;
const World = @import("physics").World;
const Scratch = @import("scratch.zig");

const IVec3 = math.IVec3;

/// One voxel resampled from one body's lattice into another's.
pub const Voxel = struct {
    coord: IVec3,
    mat: u8,
};

/// Resample `source`'s voxels into `target`'s lattice, leaving them in
/// `scratch.resampled`. Neither body is modified.
///
/// Returns whether the result is 6-connected to what `target` already holds.
pub fn into(world: *World, scratch: *Scratch, target: *const Body, source: *const Body) !bool {
    scratch.resampled.clearRetainingCapacity();
    var it = source.grid.solidIterator();
    while (it.next()) |item| {
        const coord = target.worldToVoxel(source.voxelCenterWorld(item.coord));
        if (target.grid.isSolid(coord)) continue;
        try scratch.resampled.append(world.gpa, .{ .coord = coord, .mat = item.mat });
    }
    return connectedToTarget(target, scratch.resampled.items);
}

/// Whether `placed` plus `target`'s existing voxels form one 6-connected piece.
///
/// False when `placed` is longer than the largest rubble threshold in the
/// material table. Duplicate coordinates in `placed` count as one voxel.
pub fn connectedToTarget(target: *const Body, placed: []const Voxel) bool {
    if (placed.len == 0) return true;

    var storage = [_]bool{false} ** material.fracture.max_rubble_threshold;
    if (placed.len > storage.len) return false;
    const reached = storage[0..placed.len];

    var found: usize = 0;
    var progress = true;
    while (progress) {
        progress = false;
        for (placed, 0..) |v, i| {
            if (reached[i]) continue;
            if (!touchesReached(target, placed, reached, v.coord)) continue;
            reached[i] = true;
            found += 1;
            progress = true;
        }
    }
    return found == placed.len;
}

/// Whether `coord` is face-adjacent to `target`'s grid, or to a voxel of
/// `placed` already reached, or duplicates one of those.
fn touchesReached(target: *const Body, placed: []const Voxel, reached: []const bool, coord: IVec3) bool {
    for (placed, 0..) |other, i| {
        if (reached[i] and other.coord.eql(coord)) return true;
    }
    for (Body.neighbours) |n| {
        const probe = coord.add(n);
        if (target.grid.isSolid(probe)) return true;
        for (placed, 0..) |other, i| {
            if (reached[i] and other.coord.eql(probe)) return true;
        }
    }
    return false;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const edit = @import("damage.zig");
const Chunk = @import("voxel").Chunk;

/// A refreshed static body filling the lattice box `[lo, hi]`.
fn boxBody(gpa: std.mem.Allocator, pool: *Chunk.Pool, lo: IVec3, hi: IVec3) !Body {
    var body = Body.init(pool, .static);
    _ = try body.fillBox(gpa, lo, hi, material.concrete);
    try body.refresh(gpa);
    return body;
}

fn at(x: i32, y: i32, z: i32) Voxel {
    return .{ .coord = IVec3.init(x, y, z), .mat = material.concrete };
}

test "voxels face-adjacent to the target are connected, a floating one is not" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var target = try boxBody(gpa, &pool, IVec3.zero, IVec3.init(1, 1, 1));
    defer target.deinit(gpa);

    try testing.expect(connectedToTarget(&target, &.{at(2, 0, 0)}));
    try testing.expect(!connectedToTarget(&target, &.{at(9, 9, 9)}));
}

test "a chain reaching the target is connected, and one that stops short is not" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var target = try boxBody(gpa, &pool, IVec3.zero, IVec3.zero);
    defer target.deinit(gpa);

    try testing.expect(connectedToTarget(&target, &.{ at(3, 0, 0), at(1, 0, 0), at(2, 0, 0) }));
    try testing.expect(!connectedToTarget(&target, &.{ at(3, 0, 0), at(4, 0, 0) }));
}

test "connectivity is 6-connected, so a diagonal neighbour does not count" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var target = try boxBody(gpa, &pool, IVec3.zero, IVec3.zero);
    defer target.deinit(gpa);

    try testing.expect(!connectedToTarget(&target, &.{at(1, 1, 0)}));
}

test "placing nothing is connected, and placing more than the table allows is not" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var target = try boxBody(gpa, &pool, IVec3.zero, IVec3.zero);
    defer target.deinit(gpa);

    try testing.expect(connectedToTarget(&target, &.{}));

    const oversized = try gpa.alloc(Voxel, material.fracture.max_rubble_threshold + 1);
    defer gpa.free(oversized);
    for (oversized, 0..) |*v, i| v.* = at(@intCast(i + 1), 0, 0);
    try testing.expect(!connectedToTarget(&target, oversized));
}
