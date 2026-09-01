//! The voxel-against-voxel test at the heart of contact generation.
//!
//! Each surface voxel of a moving body is treated as an oriented box one voxel
//! across. `probe` measures its centre against the other body's occupancy grid
//! and `voxelExtent` gives how far the box reaches towards the face it found, so
//! the caller's separation is `distance - extent`.
//!
//! # Which face
//!
//! Only faces exposed to air are considered, so a voxel resting on a wall is
//! pushed out along the surface normal rather than sideways through the wall.
//! The normal is always one of the *other* body's face normals. See
//! `docs/physics.md`.
//!
//! Units: metres, world space. Allocation: none. Errors: none.
//!
//! Thread safety: pure reads of the body passed in.
const std = @import("std");
const config = @import("core").constants;
const math = @import("core").math;
const Body = @import("../../body/rigid_body.zig");

const Vec3 = math.Vec3;

/// Half a voxel, in metres.
pub const half = config.voxel_size * 0.5;

/// How far before touching a contact is generated, in metres.
///
/// A contact within this distance is created with positive separation; the
/// solver only resists motion that would close the remaining gap. Larger values
/// make the contact set more stable and slightly more expensive.
pub const speculative_margin = config.voxel_size * 0.5;

/// What `probe` measured.
pub const Hit = struct {
    /// Index into `Body.neighbours` of the face measured against.
    face: usize,
    /// World-space push direction, out of the face.
    normal: Vec3,
    /// Signed distance in metres: negative inside the surface, positive within
    /// a voxel of it.
    distance: f32,
    /// Material index of the solid voxel measured against.
    material: u8,
};

/// A surface found ahead of a moving voxel centre.
pub const SweepHit = struct {
    hit: Hit,
    /// World position of the moving voxel centre at the sampled hit.
    point: Vec3,
    /// Separation at the start of the frame, along `hit.normal`.
    separation: f32,
};

/// Fraction of a voxel between probes along a fast body's frame motion.
const sweep_step: f32 = 0.5;

/// How far one of `body`'s voxels reaches from its centre along world direction
/// `dir`, in metres.
///
///   dir: unit vector in world space
///
/// The support function of a voxel-sized box under the body's rotation: half a
/// voxel along any of the body's own axes, `sqrt(3)` times that along a body
/// diagonal. Depends only on the rotation, so one value covers every voxel of
/// one body.
pub fn voxelExtent(body: *const Body, dir: Vec3) f32 {
    const local = body.dirToLocal(dir);
    return half * (@abs(local.x) + @abs(local.y) + @abs(local.z));
}

/// `voxelExtent` of one of `a`'s voxels along each of `b`'s three axes, in
/// metres.
///
/// Indexed by a `Body.neighbours` face divided by two, which covers every
/// normal `probe` can return: a box reaches equally far along an axis and its
/// negation.
pub fn axisExtents(a: *const Body, b: *const Body) [3]f32 {
    return .{
        voxelExtent(a, b.rot.rotate(Vec3.init(1, 0, 0))),
        voxelExtent(a, b.rot.rotate(Vec3.init(0, 1, 0))),
        voxelExtent(a, b.rot.rotate(Vec3.init(0, 0, 1))),
    };
}

/// Signed distance from a world point to a body's voxel surface.
///
///   other: body to test against
///   point: world-space point, normally a surface voxel centre
///
/// The distance is to the point, not to the box around it: a caller holding a
/// voxel subtracts its `voxelExtent` along the normal to get the separation.
///
/// Null when the point is neither inside nor adjacent to a solid voxel, and also
/// when it is inside a voxel with no exposed face, since there is no direction
/// to push such a point.
pub fn probe(other: *const Body, point: Vec3) ?Hit {
    const local = other.worldToLocal(point).scale(1.0 / config.voxel_size);
    const v = local.floorToI();
    const frac = Vec3.init(
        local.x - @as(f32, @floatFromInt(v.x)),
        local.y - @as(f32, @floatFromInt(v.y)),
        local.z - @as(f32, @floatFromInt(v.z)),
    );
    const to_face_by_neighbour = [6]f32{ frac.x, 1 - frac.x, frac.y, 1 - frac.y, frac.z, 1 - frac.z };

    if (other.grid.isSolid(v)) {
        var best: f32 = std.math.floatMax(f32);
        var best_i: ?usize = null;
        for (Body.neighbours, 0..) |n, i| {
            if (other.grid.isSolid(v.add(n))) continue;
            if (to_face_by_neighbour[i] < best) {
                best = to_face_by_neighbour[i];
                best_i = i;
            }
        }
        const i = best_i orelse return null;
        return .{
            .face = i,
            .normal = other.rot.rotate(Body.neighbours[i].toVec3()),
            .distance = -best * config.voxel_size,
            .material = other.grid.at(v),
        };
    }

    var best: f32 = std.math.floatMax(f32);
    var best_i: ?usize = null;
    for (Body.neighbours, 0..) |n, i| {
        if (!other.grid.isSolid(v.add(n))) continue;
        if (to_face_by_neighbour[i] < best) {
            best = to_face_by_neighbour[i];
            best_i = i;
        }
    }
    const i = best_i orelse return null;
    return .{
        .face = i,
        .normal = other.rot.rotate(Body.neighbours[i].toVec3().neg()),
        .distance = best * config.voxel_size,
        .material = other.grid.at(v.add(Body.neighbours[i])),
    };
}

/// First surface reached by a voxel centre moving through one frame.
///
/// Samples no further apart than half a voxel, so the box around the centre
/// cannot cross a one-voxel obstacle between samples. Returns the separation at
/// the frame-start pose for the speculative solver contact.
pub fn sweep(other: *const Body, point: Vec3, displacement: Vec3, extents: [3]f32) ?SweepHit {
    const distance = displacement.len();
    if (distance <= speculative_margin) return null;

    const stride = config.voxel_size * sweep_step;
    const samples: u32 = @intFromFloat(@ceil(distance / stride));
    for (1..samples + 1) |sample| {
        const t = @min(@as(f32, @floatFromInt(sample)) * stride / distance, 1.0);
        const travelled = displacement.scale(t);
        const hit = probe(other, point.add(travelled)) orelse continue;
        const at_hit = hit.distance - extents[hit.face >> 1];
        if (at_hit >= speculative_margin) continue;
        return .{
            .hit = hit,
            .point = point.add(travelled),
            .separation = at_hit - travelled.dot(hit.normal) - speculative_margin,
        };
    }
    return null;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("voxel").material;
const Chunk = @import("voxel").Chunk;

const IVec3 = math.IVec3;

test "interior voxels of a thick body produce no contact direction" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var body = Body.init(&pool, .static);
    defer body.deinit(gpa);
    _ = try body.fillBox(gpa, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), material.concrete);
    try body.refresh(gpa);

    const deep = body.voxelCenterWorld(IVec3.init(5, 5, 5));
    try testing.expect(probe(&body, deep) == null);

    const shallow = body.voxelCenterWorld(IVec3.init(5, 9, 5));
    const hit = probe(&body, shallow).?;
    try testing.expect(hit.normal.y > 0.9);
    try testing.expect(hit.distance < 0);

    const above = body.voxelCenterWorld(IVec3.init(5, 10, 5));
    const gap = probe(&body, above).?;
    try testing.expect(gap.normal.y > 0.9);
    try testing.expect(gap.distance > 0);

    try testing.expect(probe(&body, Vec3.init(50, 50, 50)) == null);
}

test "a voxel's extent grows with how far the body is turned" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var body = Body.init(&pool, .dynamic);
    defer body.deinit(gpa);
    _ = try body.fillBox(gpa, IVec3.zero, IVec3.zero, material.concrete);
    try body.refresh(gpa);

    const up = Vec3.init(0, 1, 0);
    try testing.expectApproxEqAbs(half, voxelExtent(&body, up), 1e-6);

    body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 0, 1), std.math.pi / 4.0);
    try testing.expectApproxEqAbs(half * @sqrt(2.0), voxelExtent(&body, up), 1e-6);

    body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 0, 1), std.math.pi / 2.0);
    try testing.expectApproxEqAbs(half, voxelExtent(&body, up), 1e-6);

    body.rot = math.Quat.fromAxisAngle(Vec3.init(1, 0, 0), 0.7);
    const tilted = voxelExtent(&body, up);
    try testing.expect(tilted > half);
    try testing.expect(tilted <= half * @sqrt(3.0) + 1e-6);
}

test "the axis extents cover every face a probe can return" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var a = Body.init(&pool, .dynamic);
    defer a.deinit(gpa);
    var b = Body.init(&pool, .static);
    defer b.deinit(gpa);
    _ = try a.fillBox(gpa, IVec3.zero, IVec3.zero, material.concrete);
    _ = try b.fillBox(gpa, IVec3.zero, IVec3.zero, material.concrete);
    try a.refresh(gpa);
    try b.refresh(gpa);

    a.rot = math.Quat.fromAxisAngle(Vec3.init(1, 1, 0).normalize(), 0.6);
    const extents = axisExtents(&a, &b);
    for (Body.neighbours, 0..) |n, i| {
        const along = voxelExtent(&a, b.rot.rotate(n.toVec3()));
        try testing.expectApproxEqAbs(along, extents[i >> 1], 1e-6);
    }
}
