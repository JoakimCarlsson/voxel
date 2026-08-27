//! Mip-skipping DDA through one body's voxel lattice.
//!
//! Walks cell by cell along a ray, skipping an absent chunk or an empty mip
//! block whole. Must agree with `raymarch.comp`; see AGENTS.md invariant 19.
//!
//! # Coordinates
//!
//! Everything here is in a body's voxel lattice: `Dda.cell` is an integer
//! lattice coordinate and `Dda.t` is a distance along the ray measured in
//! lattice cells. The caller converts to and from metres.
//!
//! # Skipping
//!
//! `emptyRegionAt` names the largest box around a cell known to hold no solid
//! voxel, and `jumpPast` re-seeds the traversal just beyond it. Both rely on
//! `Chunk.mip` over-reporting rather than under-reporting occupancy; see
//! AGENTS.md invariant 5.
//!
//! Allocation: none. Errors: none. Thread safety: reads of the chunk passed in.
const std = @import("std");
const math = @import("../core/math.zig");
const ray_mod = @import("ray.zig");
const Chunk = @import("../voxel/Chunk.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;
const component = ray_mod.component;

/// Voxel steps one ray may take through one body. A ray that reaches it reports
/// no hit. Mirrors `MAX_STEPS` in `raymarch.comp`.
pub const max_steps: u32 = 4096;

/// DDA traversal state, in one body's voxel lattice.
pub const Dda = struct {
    cell: IVec3,
    step: IVec3,
    t_max: Vec3,
    t_delta: Vec3,
    /// Distance along the ray, in lattice cells.
    t: f32,
    /// Axis last crossed, which is where the surface normal comes from.
    axis: u2,
};

/// Distance at which the ray leaves `cell` along one axis, from `t_enter`.
fn nextBoundary(p: f32, cell: i32, step: i32, delta: f32, t_enter: f32) f32 {
    if (step == 0) return std.math.inf(f32);
    const c: f32 = @floatFromInt(cell);
    const frac = if (step > 0) c + 1.0 - p else p - c;
    return t_enter + frac * delta;
}

/// Start a traversal at distance `t` along the ray.
pub fn seed(o: Vec3, d: Vec3, step: IVec3, delta: Vec3, t: f32, axis: u2) Dda {
    const p = o.add(d.scale(t));
    const cell = p.floorToI();
    return .{
        .cell = cell,
        .step = step,
        .t_delta = delta,
        .t = t,
        .axis = axis,
        .t_max = Vec3.init(
            nextBoundary(p.x, cell.x, step.x, delta.x, t),
            nextBoundary(p.y, cell.y, step.y, delta.y, t),
            nextBoundary(p.z, cell.z, step.z, delta.z, t),
        ),
    };
}

/// Per-axis distance between lattice planes for the direction `d`.
pub fn deltaOf(d: Vec3) Vec3 {
    return Vec3.init(
        @abs(ray_mod.invOf(d.x)),
        @abs(ray_mod.invOf(d.y)),
        @abs(ray_mod.invOf(d.z)),
    );
}

/// Move to the next cell along the nearest lattice plane.
///
/// False when the ray cannot advance, which happens only for a zero direction
/// component on the chosen axis.
pub fn advance(d: *Dda) bool {
    if (d.t_max.x < d.t_max.y and d.t_max.x < d.t_max.z) {
        if (d.step.x == 0) return false;
        d.cell.x += d.step.x;
        d.t = d.t_max.x;
        d.t_max.x += d.t_delta.x;
        d.axis = 0;
    } else if (d.t_max.y < d.t_max.z) {
        if (d.step.y == 0) return false;
        d.cell.y += d.step.y;
        d.t = d.t_max.y;
        d.t_max.y += d.t_delta.y;
        d.axis = 1;
    } else {
        if (d.step.z == 0) return false;
        d.cell.z += d.step.z;
        d.t = d.t_max.z;
        d.t_max.z += d.t_delta.z;
        d.axis = 2;
    }
    return true;
}

/// An axis-aligned region of the lattice known to hold no solid voxel.
pub const Region = struct {
    origin: Vec3,
    dim: f32,
};

/// The empty box containing `local`, or null when it may hold solid voxels.
///
/// An absent chunk is empty whole; a chunk that exists is empty over any mip
/// block its summary does not claim. Safe to skip, per AGENTS.md invariant 5.
pub fn emptyRegionAt(chunk: ?Chunk.Ptr, coord: IVec3, local: IVec3) ?Region {
    const c = chunk orelse return .{
        .origin = Chunk.chunkOrigin(coord).toVec3(),
        .dim = @floatFromInt(Chunk.dim),
    };
    if (c.mipOccupied(local)) return null;
    const block = IVec3.init(
        @divTrunc(local.x, Chunk.mip_block) * Chunk.mip_block,
        @divTrunc(local.y, Chunk.mip_block) * Chunk.mip_block,
        @divTrunc(local.z, Chunk.mip_block) * Chunk.mip_block,
    );
    return .{
        .origin = Chunk.chunkOrigin(coord).add(block).toVec3(),
        .dim = @floatFromInt(Chunk.mip_block),
    };
}

pub const Jump = enum {
    /// Landed past the empty region.
    reseeded,
    /// The jump makes no forward progress; step instead.
    stalled,
    /// The far side is past the ray's limit.
    beyond,
};

/// Re-seed the traversal just past `region`, skipping it whole.
///
/// Lands a nudge beyond the boundary plane, scaled with magnitude, so the next
/// iteration is always in a different cell. Mutates `dda` only on `.reseeded`.
pub fn jumpPast(dda: *Dda, region: Region, o: Vec3, d: Vec3, limit: f32) Jump {
    const exit = boxExit(o, d, region);
    if (!std.math.isFinite(exit.t) or !(exit.t > dda.t)) return .stalled;
    const next = exit.t + @max(1e-4, @abs(exit.t) * 1e-6);
    if (next > limit) return .beyond;
    dda.* = seed(o, d, dda.step, dda.t_delta, next, exit.axis);
    return .reseeded;
}

/// Where the ray leaves `region`, and through which axis.
fn boxExit(o: Vec3, d: Vec3, region: Region) struct { t: f32, axis: u2 } {
    var t: f32 = std.math.inf(f32);
    var axis: u2 = 0;
    inline for (.{ 0, 1, 2 }) |i| {
        const di = component(d, i);
        if (di != 0) {
            const oi = component(o, i);
            const plane = if (di > 0) component(region.origin, i) + region.dim else component(region.origin, i);
            const candidate = (plane - oi) / di;
            if (candidate < t) {
                t = candidate;
                axis = i;
            }
        }
    }
    return .{ .t = t, .axis = axis };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a traversal visits every cell along an axis exactly once" {
    const o = Vec3.init(-0.5, 0.5, 0.5);
    const d = Vec3.init(1, 0, 0);
    const step = ray_mod.stepOf(d);
    var dda = seed(o, d, step, deltaOf(d), 0, 0);

    var seen: [6]i32 = undefined;
    for (&seen) |*cell| {
        cell.* = dda.cell.x;
        try testing.expect(advance(&dda));
    }
    try testing.expectEqualSlices(i32, &.{ -1, 0, 1, 2, 3, 4 }, &seen);
}

test "a traversal cannot advance along an axis the ray does not move on" {
    const d = Vec3.init(0, 0, 0);
    var dda = seed(Vec3.zero, d, ray_mod.stepOf(d), deltaOf(d), 0, 0);
    try testing.expect(!advance(&dda));
}

test "an absent chunk is one empty region the width of a chunk" {
    const region = emptyRegionAt(null, IVec3.zero, IVec3.zero).?;
    try testing.expectEqual(@as(f32, @floatFromInt(Chunk.dim)), region.dim);
    try testing.expect(region.origin.eqlApprox(Vec3.zero, 1e-6));
}

test "jumping past an empty region lands beyond it, never short of it" {
    const o = Vec3.init(-0.5, 0.5, 0.5);
    const d = Vec3.init(1, 0, 0);
    const region: Region = .{ .origin = Vec3.splat(-8), .dim = 16 };

    var dda = seed(o, d, ray_mod.stepOf(d), deltaOf(d), 0, 0);
    try testing.expectEqual(Jump.reseeded, jumpPast(&dda, region, o, d, 1000));
    try testing.expect(dda.cell.x >= 8);

    var short = seed(o, d, ray_mod.stepOf(d), deltaOf(d), 0, 0);
    try testing.expectEqual(Jump.beyond, jumpPast(&short, region, o, d, 1));
    try testing.expectEqual(@as(f32, 0), short.t);
}

test "a region the ray cannot leave stalls instead of looping" {
    const d = Vec3.init(0, 0, 0);
    var dda = seed(Vec3.zero, d, ray_mod.stepOf(d), deltaOf(d), 0, 0);
    const region: Region = .{ .origin = Vec3.splat(-8), .dim = 16 };
    try testing.expectEqual(Jump.stalled, jumpPast(&dda, region, Vec3.zero, d, 1000));
}
