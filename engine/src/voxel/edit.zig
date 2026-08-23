//! Destructive and constructive voxel edits on a `Body`.
//!
//! Carving only clears voxels, so it never allocates and is safe inside the
//! frame loop. Filling may allocate chunks and is intended for scene setup.
//!
//! Every function here sets `Body.dirty` when it changes anything. The caller
//! must still run `Body.refresh` (or `World.step`, which does it) before the
//! derived data is read.
//!
//! These functions edit voxels only. They do not relabel components, so a carve
//! that severs a structure has no effect until the collapse pass runs.
const std = @import("std");
const config = @import("../config.zig");
const math = @import("../math.zig");
const Body = @import("Body.zig");
const Chunk = @import("Chunk.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

pub const Result = struct {
    removed: u32 = 0,

    pub fn changed(r: Result) bool {
        return r.removed > 0;
    }
};

/// Remove every voxel whose centre lies inside a world-space sphere.
///
///   body:         body to carve; may be static or dynamic
///   center_world: sphere centre in world metres
///   radius:       sphere radius in metres; <= 0 is a no-op
///
/// Returns the number of voxels removed. Sets `body.dirty` if that is non-zero.
///
/// Works in the body's local space, so a rotated body is handled without
/// transforming each voxel. Never allocates.
///
/// Complexity: O(voxels in the sphere's bounding box).
pub fn carveSphere(body: *Body, center_world: Vec3, radius: f32) Result {
    if (radius <= 0) return .{};
    const center = body.worldToLocal(center_world);
    const r2 = radius * radius;

    const lo = center.sub(Vec3.splat(radius)).scale(1.0 / config.voxel_size).floorToI();
    const hi = center.add(Vec3.splat(radius)).scale(1.0 / config.voxel_size).floorToI();

    var out: Result = .{};
    var z = lo.z;
    while (z <= hi.z) : (z += 1) {
        var y = lo.y;
        while (y <= hi.y) : (y += 1) {
            var x = lo.x;
            while (x <= hi.x) : (x += 1) {
                const v = IVec3.init(x, y, z);
                if (Body.voxelCenter(v).sub(center).lenSq() > r2) continue;
                if (body.grid.clear(v)) out.removed += 1;
            }
        }
    }
    if (out.removed > 0) body.dirty = true;
    return out;
}

/// Fill an inclusive box of voxel coordinates with one material.
///
///   lo, hi: inclusive corners in voxel coordinates; `hi` must be >= `lo` per
///           axis or nothing is written
///   mat:    material index; air clears instead of filling
///
/// Returns the number of voxels whose occupancy changed. Sets `body.dirty` if
/// that is non-zero.
///
/// Allocates chunks as needed. Errors: `error.OutOfMemory`, possibly after a
/// partial fill.
pub fn fillBox(gpa: std.mem.Allocator, body: *Body, lo: IVec3, hi: IVec3, mat: u8) !u32 {
    var added: u32 = 0;
    var z = lo.z;
    while (z <= hi.z) : (z += 1) {
        var y = lo.y;
        while (y <= hi.y) : (y += 1) {
            var x = lo.x;
            while (x <= hi.x) : (x += 1) {
                if (try body.grid.set(gpa, IVec3.init(x, y, z), mat)) added += 1;
            }
        }
    }
    if (added > 0) body.dirty = true;
    return added;
}

/// Fill a box, then clear its interior, leaving a shell.
///
///   lo, hi:    inclusive corners in voxel coordinates
///   thickness: wall thickness in voxels; a box smaller than twice this is left
///              solid
///   mat:       material index
///
/// Returns the net number of voxels added.
///
/// Errors: `error.OutOfMemory`.
pub fn fillBoxShell(
    gpa: std.mem.Allocator,
    body: *Body,
    lo: IVec3,
    hi: IVec3,
    thickness: i32,
    mat: u8,
) !u32 {
    const added = try fillBox(gpa, body, lo, hi, mat);
    const ilo = IVec3.init(lo.x + thickness, lo.y + thickness, lo.z + thickness);
    const ihi = IVec3.init(hi.x - thickness, hi.y - thickness, hi.z - thickness);
    if (ilo.x > ihi.x or ilo.y > ihi.y or ilo.z > ihi.z) return added;

    var removed: u32 = 0;
    var z = ilo.z;
    while (z <= ihi.z) : (z += 1) {
        var y = ilo.y;
        while (y <= ihi.y) : (y += 1) {
            var x = ilo.x;
            while (x <= ihi.x) : (x += 1) {
                if (body.grid.clear(IVec3.init(x, y, z))) removed += 1;
            }
        }
    }
    return added - removed;
}

const testing = std.testing;

test "carve sphere removes a ball of voxels and nothing else" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    _ = try fillBox(testing.allocator, &b, IVec3.init(0, 0, 0), IVec3.init(19, 19, 19), 1);
    const before = b.grid.solid;
    b.recomputeMass();

    // Radius of 5 voxels, centred on the block.
    const center = b.voxelCenterWorld(IVec3.init(10, 10, 10));
    const radius = 5.0 * config.voxel_size;
    const res = carveSphere(&b, center, radius);

    try testing.expect(res.changed());
    try testing.expectEqual(before - res.removed, b.grid.solid);
    try testing.expect(b.dirty);

    // The centre is gone, a voxel well outside the sphere is not.
    try testing.expect(!b.grid.isSolid(IVec3.init(10, 10, 10)));
    try testing.expect(b.grid.isSolid(IVec3.init(0, 0, 0)));

    // Every removed voxel really was inside the sphere: the count matches a
    // straight analytic sweep of the same volume.
    var expected: u32 = 0;
    var z: i32 = 0;
    while (z < 20) : (z += 1) {
        var y: i32 = 0;
        while (y < 20) : (y += 1) {
            var x: i32 = 0;
            while (x < 20) : (x += 1) {
                const v = IVec3.init(x, y, z);
                const d = Body.voxelCenter(v).sub(b.worldToLocal(center)).lenSq();
                if (d <= radius * radius) expected += 1;
            }
        }
    }
    try testing.expectEqual(expected, res.removed);
}

test "carve sphere works through a rotated transform" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(testing.allocator);

    _ = try fillBox(testing.allocator, &b, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), 1);
    b.pos = Vec3.init(3, -2, 8);
    b.rot = math.Quat.fromAxisAngle(Vec3.init(0.2, 0.9, -0.3), 1.3);
    b.recomputeMass();

    const target = IVec3.init(4, 5, 6);
    const res = carveSphere(&b, b.voxelCenterWorld(target), 0.6 * config.voxel_size);
    try testing.expect(res.removed >= 1);
    try testing.expect(!b.grid.isSolid(target));
}

test "carving nothing reports no change" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    _ = try fillBox(testing.allocator, &b, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), 1);
    b.dirty = false;

    const res = carveSphere(&b, Vec3.init(100, 100, 100), 1.0);
    try testing.expect(!res.changed());
    try testing.expect(!b.dirty);

    // A zero or negative radius is a no-op rather than an assert.
    try testing.expect(!carveSphere(&b, Vec3.zero, 0).changed());
}

test "shell leaves walls one voxel thick" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    const n = try fillBoxShell(testing.allocator, &b, IVec3.init(0, 0, 0), IVec3.init(4, 4, 4), 1, 1);
    // 5^3 minus the 3^3 interior.
    try testing.expectEqual(@as(u32, 125 - 27), n);
    try testing.expectEqual(@as(u64, 125 - 27), b.grid.solid);
    try testing.expect(b.grid.isSolid(IVec3.init(0, 2, 2)));
    try testing.expect(!b.grid.isSolid(IVec3.init(2, 2, 2)));
}
