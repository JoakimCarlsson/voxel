//! Voxel writes on a `Grid`, in the grid's own voxel and local space.
//!
//! Nothing here takes a body or world space, and nothing here sets `dirty`.
//! `Body.fillBox`, `Body.fillBoxShell`, `Body.fillSphere` and
//! `Body.carveSphereLocal` are the body-level wrappers that do; `destruction/damage.zig` is the world-space one.
//!
//! Clearing never allocates, so it is safe inside the frame loop. Filling may
//! allocate chunks.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("core").constants;
const math = @import("core").math;
const Grid = @import("region.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// Centre of voxel `v` in the grid's local space, in metres.
pub inline fn voxelCenter(v: IVec3) Vec3 {
    return Vec3.init(
        (@as(f32, @floatFromInt(v.x)) + 0.5) * config.voxel_size,
        (@as(f32, @floatFromInt(v.y)) + 0.5) * config.voxel_size,
        (@as(f32, @floatFromInt(v.z)) + 0.5) * config.voxel_size,
    );
}

/// Remove every voxel whose centre lies inside a local-space sphere.
///
///   center: sphere centre in local metres
///   radius: sphere radius in metres; <= 0 is a no-op
///
/// Returns the number of voxels removed. Never allocates.
///
/// Complexity: O(voxels in the sphere's bounding box).
pub fn carveSphere(grid: *Grid, center: Vec3, radius: f32) u32 {
    if (radius <= 0) return 0;
    const r2 = radius * radius;

    const lo = center.sub(Vec3.splat(radius)).scale(1.0 / config.voxel_size).floorToI();
    const hi = center.add(Vec3.splat(radius)).scale(1.0 / config.voxel_size).floorToI();

    var removed: u32 = 0;
    var z = lo.z;
    while (z <= hi.z) : (z += 1) {
        var y = lo.y;
        while (y <= hi.y) : (y += 1) {
            var x = lo.x;
            while (x <= hi.x) : (x += 1) {
                const v = IVec3.init(x, y, z);
                if (voxelCenter(v).sub(center).lenSq() > r2) continue;
                if (grid.clear(v)) removed += 1;
            }
        }
    }
    return removed;
}

/// List every solid voxel whose centre lies inside a local-space sphere.
///
///   center: sphere centre in local metres
///   radius: sphere radius in metres; <= 0 lists nothing
///   out:    cleared first, then filled in the grid's own scan order
///
/// The grid is not changed: this is what a caller uses to find out what a
/// `carveSphere` of the same sphere would take away, before deciding what to do
/// with it.
///
/// `out` must already hold capacity for the sphere's bounding box, which
/// `config.impact_crater_voxels` bounds for the largest sphere the impact phase
/// can ask for. Appending past its capacity is a programming error and asserts.
///
/// Never allocates. Complexity: O(voxels in the sphere's bounding box).
pub fn sphereVoxels(
    grid: *const Grid,
    center: Vec3,
    radius: f32,
    out: *std.ArrayList(IVec3),
) void {
    out.clearRetainingCapacity();
    if (radius <= 0) return;
    const r2 = radius * radius;

    const lo = center.sub(Vec3.splat(radius)).scale(1.0 / config.voxel_size).floorToI();
    const hi = center.add(Vec3.splat(radius)).scale(1.0 / config.voxel_size).floorToI();

    var z = lo.z;
    while (z <= hi.z) : (z += 1) {
        var y = lo.y;
        while (y <= hi.y) : (y += 1) {
            var x = lo.x;
            while (x <= hi.x) : (x += 1) {
                const v = IVec3.init(x, y, z);
                if (voxelCenter(v).sub(center).lenSq() > r2) continue;
                if (grid.isSolid(v)) out.appendAssumeCapacity(v);
            }
        }
    }
}

/// Fill an inclusive box of voxel coordinates with one material.
///
///   lo, hi: inclusive corners in voxel coordinates; `hi` must be >= `lo` per
///           axis or nothing is written
///   mat:    material index; air clears instead of filling
///
/// Returns the number of voxels whose occupancy changed.
///
/// Allocates chunks as needed. Errors: `error.OutOfMemory`, possibly after a
/// partial fill.
pub fn fillBox(gpa: std.mem.Allocator, grid: *Grid, lo: IVec3, hi: IVec3, mat: u8) !u32 {
    var added: u32 = 0;
    var z = lo.z;
    while (z <= hi.z) : (z += 1) {
        var y = lo.y;
        while (y <= hi.y) : (y += 1) {
            var x = lo.x;
            while (x <= hi.x) : (x += 1) {
                if (try grid.set(gpa, IVec3.init(x, y, z), mat)) added += 1;
            }
        }
    }
    return added;
}

/// Set every voxel whose centre lies inside a local-space sphere to one material.
///
///   center: sphere centre in local metres
///   radius: sphere radius in metres; <= 0 is a no-op
///   mat:    material index; air clears instead of filling
///
/// Returns the number of voxels whose occupancy changed.
///
/// Allocates chunks as needed. Errors: `error.OutOfMemory`, possibly after a
/// partial fill.
pub fn fillSphere(gpa: std.mem.Allocator, grid: *Grid, center: Vec3, radius: f32, mat: u8) !u32 {
    if (radius <= 0) return 0;
    const r2 = radius * radius;

    const lo = center.sub(Vec3.splat(radius)).scale(1.0 / config.voxel_size).floorToI();
    const hi = center.add(Vec3.splat(radius)).scale(1.0 / config.voxel_size).floorToI();

    var added: u32 = 0;
    var z = lo.z;
    while (z <= hi.z) : (z += 1) {
        var y = lo.y;
        while (y <= hi.y) : (y += 1) {
            var x = lo.x;
            while (x <= hi.x) : (x += 1) {
                const v = IVec3.init(x, y, z);
                if (voxelCenter(v).sub(center).lenSq() > r2) continue;
                if (try grid.set(gpa, v, mat)) added += 1;
            }
        }
    }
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
    grid: *Grid,
    lo: IVec3,
    hi: IVec3,
    thickness: i32,
    mat: u8,
) !u32 {
    const added = try fillBox(gpa, grid, lo, hi, mat);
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
                if (grid.clear(IVec3.init(x, y, z))) removed += 1;
            }
        }
    }
    return added - removed;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const Chunk = @import("chunk.zig");

test "a filled box writes exactly the voxels its corners span" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    const added = try fillBox(gpa, &grid, IVec3.init(0, 0, 0), IVec3.init(1, 1, 1), 1);
    try testing.expectEqual(@as(u32, 8), added);
    try testing.expectEqual(@as(u64, 8), grid.solid);
}

test "a shell leaves its interior empty" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    _ = try fillBoxShell(gpa, &grid, IVec3.init(0, 0, 0), IVec3.init(4, 4, 4), 1, 1);
    try testing.expect(grid.isSolid(IVec3.init(0, 0, 0)));
    try testing.expect(!grid.isSolid(IVec3.init(2, 2, 2)));
}

test "a filled sphere writes a ball and nothing outside it" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    const center = voxelCenter(IVec3.init(4, 4, 4));
    const added = try fillSphere(gpa, &grid, center, config.voxel_size * 4, 1);

    try testing.expectEqual(@as(u64, added), grid.solid);
    try testing.expect(grid.isSolid(IVec3.init(4, 4, 4)));
    try testing.expect(grid.isSolid(IVec3.init(0, 4, 4)));
    try testing.expect(!grid.isSolid(IVec3.init(0, 0, 0)));
    try testing.expect(!grid.isSolid(IVec3.init(8, 8, 8)));
    try testing.expect(added < 9 * 9 * 9);
}

test "carving a sphere in local space removes a ball and nothing else" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    _ = try fillBox(gpa, &grid, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), 1);
    const before = grid.solid;
    const center = voxelCenter(IVec3.init(5, 5, 5));
    const removed = carveSphere(&grid, center, config.voxel_size * 2);

    try testing.expect(removed > 0);
    try testing.expectEqual(before - removed, grid.solid);
    try testing.expect(!grid.isSolid(IVec3.init(5, 5, 5)));
    try testing.expect(grid.isSolid(IVec3.init(0, 0, 0)));
}

test "a zero radius carve removes nothing" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    _ = try fillBox(gpa, &grid, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), 1);
    try testing.expectEqual(@as(u32, 0), carveSphere(&grid, Vec3.zero, 0));
}
