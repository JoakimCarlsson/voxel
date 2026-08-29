//! Damage: world-space voxel removal on a body.
//!
//! Carving only clears voxels, so it never allocates and is safe inside the
//! frame loop. It sets `Body.dirty` when it changes anything; the caller must
//! still run `Body.refresh`, or a world step, before the derived data is read.
//!
//! This edits voxels only. It does not relabel components, so a carve that
//! severs a structure has no effect until the fracture pass runs.
//!
//! To add material rather than remove it, use `Body.fillBox`.
//!
//! Thread safety: none.
const std = @import("std");
const Body = @import("../physics/body/rigid_body.zig");
const math = @import("core").math;

const Vec3 = math.Vec3;

pub const Result = struct {
    removed: u32 = 0,

    pub fn changed(r: Result) bool {
        return r.removed > 0;
    }
};

/// Remove every voxel of `body` whose centre lies inside a world-space sphere.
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
    return .{ .removed = body.carveSphereLocal(body.worldToLocal(center_world), radius) };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const config = @import("core").constants;
const material = @import("voxel").material;
const Chunk = @import("voxel").Chunk;
const IVec3 = math.IVec3;

test "carve sphere removes a ball of voxels and nothing else" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var body = Body.init(&pool, .static);
    defer body.deinit(gpa);

    _ = try body.fillBox(gpa, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), material.concrete);
    const before = body.grid.solid;

    const center = body.voxelCenterWorld(IVec3.init(5, 5, 5));
    const out = carveSphere(&body, center, config.voxel_size * 2);

    try testing.expect(out.changed());
    try testing.expectEqual(before - out.removed, body.grid.solid);
    try testing.expect(!body.grid.isSolid(IVec3.init(5, 5, 5)));
    try testing.expect(body.grid.isSolid(IVec3.init(0, 0, 0)));
}

test "carving marks the body dirty and a miss leaves it clean" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var body = Body.init(&pool, .static);
    defer body.deinit(gpa);

    _ = try body.fillBox(gpa, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), material.concrete);
    try body.refresh(gpa);
    try testing.expect(!body.dirty);

    _ = carveSphere(&body, Vec3.init(1000, 1000, 1000), 1);
    try testing.expect(!body.dirty);

    _ = carveSphere(&body, body.voxelCenterWorld(IVec3.init(1, 1, 1)), config.voxel_size);
    try testing.expect(body.dirty);
}

test "a rotated body is carved where its voxels actually are" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var body = Body.init(&pool, .dynamic);
    defer body.deinit(gpa);

    _ = try body.fillBox(gpa, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), material.concrete);
    try body.refresh(gpa);
    body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 1, 0), 0.7);

    const target = IVec3.init(2, 2, 2);
    const out = carveSphere(&body, body.voxelCenterWorld(target), config.voxel_size * 0.6);
    try testing.expect(out.changed());
    try testing.expect(!body.grid.isSolid(target));
}
