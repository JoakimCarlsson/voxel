//! Mass properties derived from a voxel region: total mass, centre of mass and
//! the inertia tensor about it.
//!
//! Mass comes from each voxel's material density times the voxel volume, so
//! carving voxels away changes all three. A body that recomputes these must
//! also shift its position by the centre-of-mass delta, or the remaining voxels
//! move in the world; see `physics/body/rigid_body.zig`.
//!
//! Units: kilograms, metres, and kg*m^2 for inertia. The tensor is in the
//! region's local space, about the centre of mass.
//!
//! Allocation: none.
//!
//! Thread safety: none. Reads the region and writes nothing.
const std = @import("std");
const core = @import("core");
const voxel = @import("voxel");

const Vec3 = core.math.Vec3;
const Mat3 = core.math.Mat3;
const Quat = core.math.Quat;
const config = core.constants;
const material = voxel.material;
const Grid = voxel.Grid;

/// What a region's voxels weigh and how they resist being spun.
///
/// `inv_mass` and `inv_inertia_local` are zero for anything the solver does not
/// integrate.
pub const Properties = struct {
    /// Total mass in kilograms. Zero for a region with no solid voxels.
    mass: f32 = 0,
    /// 1/`mass`, or zero when the body is not dynamic or has no mass.
    inv_mass: f32 = 0,
    /// Centre of mass in local metres.
    com: Vec3 = .zero,
    /// Inverse inertia tensor about `com`, in local space. Zero when the body
    /// is not dynamic.
    inv_inertia_local: Mat3 = .zero,

    pub const none: Properties = .{};
};

/// Mass, centre of mass and inverse inertia of `grid`.
///
///   dynamic: false leaves `inv_mass` and `inv_inertia_local` zero, so the
///            solver cannot move the body
///
/// Returns `Properties.none` for a region whose voxels all have zero density.
/// Never allocates.
///
/// Complexity: two passes over the solid voxels.
pub fn fromGrid(grid: *const Grid, dynamic: bool) Properties {
    const total = totalMass(grid);
    if (total <= 0) return .none;

    const com = centreOfMass(grid, total);
    if (!dynamic) return .{ .mass = total, .com = com };

    return .{
        .mass = total,
        .inv_mass = 1.0 / total,
        .com = com,
        .inv_inertia_local = inverseInertia(grid, com, total),
    };
}

/// The inertia tensor `inv_inertia_local` describes, rotated into world space.
///
/// Zero in, zero out, so a static or kinematic body stays immovable.
pub fn invInertiaWorld(inv_inertia_local: Mat3, rot: Quat) Mat3 {
    const r = Mat3.fromQuat(rot);
    return r.mul(inv_inertia_local).mul(r.transpose());
}

fn voxelMass(mat: u8) f32 {
    return material.physical.density(mat) * config.voxelVolume();
}

fn totalMass(grid: *const Grid) f32 {
    var total: f32 = 0;
    var it = grid.solidIterator();
    while (it.next()) |item| {
        const m = voxelMass(item.mat);
        if (m > 0) total += m;
    }
    return total;
}

fn centreOfMass(grid: *const Grid, total: f32) Vec3 {
    var weighted: Vec3 = .zero;
    var it = grid.solidIterator();
    while (it.next()) |item| {
        const m = voxelMass(item.mat);
        if (m <= 0) continue;
        weighted = weighted.add(voxel.edit.voxelCenter(item.coord).scale(m));
    }
    return weighted.scale(1.0 / total);
}

/// Inverse inertia about `com`.
///
/// Non-zero even for a single voxel: each contributes its own tensor as well as
/// its parallel-axis term. A tensor that cannot be inverted falls back to a
/// sphere of the same mass.
fn inverseInertia(grid: *const Grid, com: Vec3, total: f32) Mat3 {
    const self_term = config.voxel_size * config.voxel_size / 6.0;
    var inertia: Mat3 = .zero;

    var it = grid.solidIterator();
    while (it.next()) |item| {
        const m = voxelMass(item.mat);
        if (m <= 0) continue;
        const r = voxel.edit.voxelCenter(item.coord).sub(com);
        const rr = r.lenSq();
        inertia.m[0] += m * (rr - r.x * r.x + self_term);
        inertia.m[1] += m * (-r.x * r.y);
        inertia.m[2] += m * (-r.x * r.z);
        inertia.m[3] += m * (-r.y * r.x);
        inertia.m[4] += m * (rr - r.y * r.y + self_term);
        inertia.m[5] += m * (-r.y * r.z);
        inertia.m[6] += m * (-r.z * r.x);
        inertia.m[7] += m * (-r.z * r.y);
        inertia.m[8] += m * (rr - r.z * r.z + self_term);
    }

    return inertia.inverse() orelse fallback: {
        const i = 0.4 * total * config.voxel_size * config.voxel_size;
        break :fallback Mat3.diagonal(Vec3.splat(1.0 / i));
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const IVec3 = core.math.IVec3;
const Chunk = voxel.Chunk;

test "an empty region has no mass and no inertia" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);

    const props = fromGrid(&grid, true);
    try testing.expectEqual(@as(f32, 0), props.mass);
    try testing.expectEqual(@as(f32, 0), props.inv_mass);
}

test "mass is density times volume summed over the voxels" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);
    _ = try voxel.edit.fillBox(gpa, &grid, IVec3.zero, IVec3.init(1, 1, 1), material.concrete);

    const props = fromGrid(&grid, true);
    const expected = 8 * material.physical.density(material.concrete) * config.voxelVolume();
    try testing.expectApproxEqRel(expected, props.mass, 1e-5);
    try testing.expectApproxEqRel(1.0 / expected, props.inv_mass, 1e-5);
}

test "the centre of mass of a uniform box is its middle" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);
    _ = try voxel.edit.fillBox(gpa, &grid, IVec3.zero, IVec3.init(3, 3, 3), material.concrete);

    const props = fromGrid(&grid, true);
    const middle = config.voxel_size * 2.0;
    try testing.expectApproxEqAbs(middle, props.com.x, 1e-5);
    try testing.expectApproxEqAbs(middle, props.com.y, 1e-5);
    try testing.expectApproxEqAbs(middle, props.com.z, 1e-5);
}

test "a body that is not dynamic gets mass and a centre but no inverses" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);
    _ = try voxel.edit.fillBox(gpa, &grid, IVec3.zero, IVec3.init(2, 2, 2), material.concrete);

    const props = fromGrid(&grid, false);
    try testing.expect(props.mass > 0);
    try testing.expectEqual(@as(f32, 0), props.inv_mass);
    try testing.expectEqual(Mat3.zero, props.inv_inertia_local);
}

test "a single voxel still resists rotation" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var grid = Grid.init(&pool);
    defer grid.deinit(gpa);
    _ = try voxel.edit.fillBox(gpa, &grid, IVec3.zero, IVec3.zero, material.concrete);

    const props = fromGrid(&grid, true);
    try testing.expect(props.inv_inertia_local.m[0] > 0);
    try testing.expect(std.math.isFinite(props.inv_inertia_local.m[0]));
}

test "rotating the inertia of a static body leaves it zero" {
    try testing.expectEqual(Mat3.zero, invInertiaWorld(Mat3.zero, Quat.identity));
}
