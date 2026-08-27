//! Query shapes and world-space volumes, and how they meet a body's lattice.
//!
//! A `Shape` is what a sweep pushes through the world; a `Volume` is a region an
//! overlap tests bodies against.
//!
//! # Precision against a rotated body
//!
//! `latticeRange` is the lattice bounding box of the volume's eight world
//! corners, so it contains the true intersection and never misses part of it. A
//! `.sphere` volume stays exact, because `contains` re-tests every voxel centre;
//! an `.aabb` volume is conservative.
//!
//! Units: metres, world space. Allocation: none. Errors: none.
//!
//! Thread safety: pure reads of the bodies passed in.
const std = @import("std");
const config = @import("../core/config.zig");
const math = @import("../core/math.zig");
const Body = @import("../voxel/Body.zig");
const Grid = @import("../voxel/Grid.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// A shape swept through the world.
pub const Shape = union(enum) {
    /// Half extents in metres, axis-aligned in world space and staying that way
    /// along the sweep.
    aabb: Vec3,
    /// Radius in metres.
    sphere: f32,
};

/// A world-space region a query tests bodies against.
pub const Volume = union(enum) {
    aabb: Body.Aabb,
    sphere: struct { center: Vec3, radius: f32 },

    /// The volume's own world bounding box, for the broadphase.
    pub fn bounds(self: Volume) Body.Aabb {
        return switch (self) {
            .aabb => |b| b,
            .sphere => |s| .{
                .min = s.center.sub(Vec3.splat(s.radius)),
                .max = s.center.add(Vec3.splat(s.radius)),
            },
        };
    }
};

/// The shape `shape` occupies with its centre at `center`, as a `Volume`.
pub fn shapeAt(shape: Shape, center: Vec3) Volume {
    return switch (shape) {
        .aabb => |h| .{ .aabb = .{ .min = center.sub(h), .max = center.add(h) } },
        .sphere => |r| .{ .sphere = .{ .center = center, .radius = r } },
    };
}

/// Half extents of `shape`'s world bounding box, in metres.
pub fn halfExtents(shape: Shape) Vec3 {
    return switch (shape) {
        .aabb => |h| h,
        .sphere => |r| Vec3.splat(r),
    };
}

/// The box grown by `half`, which may differ per axis.
pub fn grow(box: Body.Aabb, half: Vec3) Body.Aabb {
    return .{ .min = box.min.sub(half), .max = box.max.add(half) };
}

/// The lattice box of `body` that `volume` can reach, or null when it reaches
/// none of it.
///
/// Conservative for a rotated body: it is the lattice bounding box of the
/// volume's eight world corners, which contains the true intersection.
pub fn latticeRange(body: *const Body, volume: Volume) ?Grid.Bounds {
    const bounds = body.voxelBounds() orelse return null;
    const box = volume.bounds();

    var lo = Vec3.splat(std.math.floatMax(f32));
    var hi = Vec3.splat(-std.math.floatMax(f32));
    for (0..8) |i| {
        const corner = Vec3.init(
            if (i & 1 != 0) box.max.x else box.min.x,
            if (i & 2 != 0) box.max.y else box.min.y,
            if (i & 4 != 0) box.max.z else box.min.z,
        );
        const l = body.worldToLocal(corner).scale(1.0 / config.voxel_size);
        lo = Vec3.init(@min(lo.x, l.x), @min(lo.y, l.y), @min(lo.z, l.z));
        hi = Vec3.init(@max(hi.x, l.x), @max(hi.y, l.y), @max(hi.z, l.z));
    }

    const min = lo.floorToI().max(bounds.min);
    const max = hi.floorToI().min(bounds.max);
    if (min.x > max.x or min.y > max.y or min.z > max.z) return null;
    return .{ .min = min, .max = max };
}

/// Solid voxels of `body` inside `volume`.
pub fn countIn(body: *const Body, volume: Volume) u32 {
    const range = latticeRange(body, volume) orelse return 0;
    var n: u32 = 0;
    var z = range.min.z;
    while (z <= range.max.z) : (z += 1) {
        var y = range.min.y;
        while (y <= range.max.y) : (y += 1) {
            var x = range.min.x;
            while (x <= range.max.x) : (x += 1) {
                const v = IVec3.init(x, y, z);
                if (!body.grid.isSolid(v)) continue;
                if (!contains(body, volume, v)) continue;
                n += 1;
            }
        }
    }
    return n;
}

/// The first solid voxel of `body` inside `volume`, in lattice order.
pub fn found(body: *const Body, volume: Volume) ?IVec3 {
    const range = latticeRange(body, volume) orelse return null;
    var z = range.min.z;
    while (z <= range.max.z) : (z += 1) {
        var y = range.min.y;
        while (y <= range.max.y) : (y += 1) {
            var x = range.min.x;
            while (x <= range.max.x) : (x += 1) {
                const v = IVec3.init(x, y, z);
                if (!body.grid.isSolid(v)) continue;
                if (!contains(body, volume, v)) continue;
                return v;
            }
        }
    }
    return null;
}

/// Whether voxel `v` of `body` is inside `volume`.
///
/// A sphere measures from the voxel centre with half a voxel of extra reach, so
/// a voxel it clips counts. A box is already decided by `latticeRange`.
pub fn contains(body: *const Body, volume: Volume, v: IVec3) bool {
    return switch (volume) {
        .aabb => true,
        .sphere => |s| blk: {
            const reach = s.radius + config.voxel_size * 0.5;
            break :blk body.voxelCenterWorld(v).sub(s.center).lenSq() <= reach * reach;
        },
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("../voxel/material.zig");
const edit = @import("../voxel/edit.zig");
const Chunk = @import("../voxel/Chunk.zig");

test "a sphere volume bounds itself as the box that contains it" {
    const box = (Volume{ .sphere = .{ .center = Vec3.init(1, 2, 3), .radius = 2 } }).bounds();
    try testing.expect(box.min.eqlApprox(Vec3.init(-1, 0, 1), 1e-6));
    try testing.expect(box.max.eqlApprox(Vec3.init(3, 4, 5), 1e-6));
}

test "a shape reports the same half extents it occupies when placed" {
    const sphere: Shape = .{ .sphere = 0.5 };
    try testing.expect(halfExtents(sphere).eqlApprox(Vec3.splat(0.5), 1e-6));
    const placed = shapeAt(sphere, Vec3.init(1, 0, 0));
    try testing.expect(placed.bounds().min.eqlApprox(Vec3.init(0.5, -0.5, -0.5), 1e-6));
}

test "the volume scan agrees with the voxel count" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var body = Body.init(&pool, .static);
    defer body.deinit(testing.allocator);
    _ = try edit.fillBox(testing.allocator, &body, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), material.concrete);
    try body.refresh(testing.allocator);

    const near: Volume = .{ .sphere = .{ .center = Vec3.zero, .radius = 0.05 } };
    const far: Volume = .{ .sphere = .{ .center = Vec3.init(0, 100, 0), .radius = 1 } };
    try testing.expect(found(&body, near) != null);
    try testing.expect(found(&body, far) == null);
    try testing.expectEqual(@as(u32, 0), countIn(&body, far));
    try testing.expectEqual(@as(u32, 64), countIn(&body, .{ .aabb = .{
        .min = Vec3.splat(-1),
        .max = Vec3.splat(1),
    } }));
}
