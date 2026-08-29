//! Volume overlap queries: which bodies are inside a box or a sphere, and
//! whether two bodies share a voxel.
//!
//! `overlapAabb` and `overlapSphere` answer for a world-space volume against the
//! whole registry; `bodiesOverlap` answers for one pair, which is what the
//! sensor phase and the debris merge use.
//!
//! Results are in slot order. Bodies past the end of the caller's slice are
//! dropped and counted in `Results.dropped`, which is not an error; see
//! AGENTS.md invariant 4.
//!
//! Units: metres, world space. Allocation: none. Errors: none.
//!
//! Thread safety: none.
const std = @import("std");
const filter_mod = @import("filter.zig");
const math = @import("core").math;
const profile = @import("core").profile;
const shapes = @import("../collision/shapes.zig");
const Body = @import("../body/rigid_body.zig");
const Bvh = @import("../collision/broadphase/bvh.zig");
const candidates_mod = @import("candidates.zig");

const Candidates = candidates_mod.Candidates;
const CandidateBuf = candidates_mod.CandidateBuf;
const Filter = filter_mod.Filter;
const Overlap = filter_mod.Overlap;
const Results = filter_mod.Results;
const Volume = shapes.Volume;
const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// Every body whose voxels lie inside `box`, written into `out`.
///
///   box: world-space axis-aligned region in metres
///
/// At `.body` precision a body is reported when its bounding box meets `box`,
/// and `Overlap.voxels` is 0. At `.voxel` precision only bodies with a solid
/// voxel inside `box` are reported, and `Overlap.voxels` counts them; a rotated
/// body makes that count conservative, because the region is transformed into
/// the body's lattice as a box.
///
/// Allocation: none. Errors: none.
///
/// Complexity: O(log bodies) box tests, plus at `.voxel` precision one occupancy
/// read per lattice cell of the intersection.
///
/// Thread safety: none.
pub fn overlapAabb(
    bodies: *Body.Map,
    tree: *const Bvh,
    box: Body.Aabb,
    filter: Filter,
    out: []Overlap,
) Results(Overlap) {
    return overlapVolume(bodies, tree, .{ .aabb = box }, filter, out);
}

/// Every body whose voxels lie inside the sphere at `center`, into `out`.
///
/// `overlapAabb`'s contract, with the sphere applied per voxel at `.voxel`
/// precision. That test stays exact against a rotated body.
///
/// Allocation: none. Errors: none.
///
/// Thread safety: none.
pub fn overlapSphere(
    bodies: *Body.Map,
    tree: *const Bvh,
    center: Vec3,
    radius: f32,
    filter: Filter,
    out: []Overlap,
) Results(Overlap) {
    return overlapVolume(
        bodies,
        tree,
        .{ .sphere = .{ .center = center, .radius = radius } },
        filter,
        out,
    );
}

fn overlapVolume(
    bodies: *Body.Map,
    tree: *const Bvh,
    volume: Volume,
    filter: Filter,
    out: []Overlap,
) Results(Overlap) {
    const zone = profile.begin(.query);
    defer zone.end();
    profile.count(.queries, 1);

    var buf: CandidateBuf = undefined;
    var len: usize = 0;
    var dropped: u32 = 0;
    var it = Candidates.inRegion(bodies, tree, filter, volume.bounds(), &buf);
    while (it.next()) |entry| {
        var found_voxels: u32 = 0;
        if (filter.precision == .voxel) {
            found_voxels = shapes.countIn(entry.body, volume);
            if (found_voxels == 0) continue;
        }
        if (len == out.len) {
            dropped += 1;
            continue;
        }
        out[len] = .{ .body = entry.id, .voxels = found_voxels };
        len += 1;
    }
    profile.count(.query_results_dropped, dropped);
    return .{ .items = out[0..len], .dropped = dropped };
}

/// Whether any solid voxel of `a` sits inside a solid voxel of `b`.
///
/// Voxel granularity: `a`'s voxel centres are sampled against `b`'s occupancy,
/// so two bodies overlapping by less than half a voxel can pass each other.
///
/// Asymmetric in cost only: it scans the region of `a` that `b`'s bounds reach.
///
/// Allocation: none. Complexity: O(cells of the intersection).
///
/// Thread safety: none.
pub fn bodiesOverlap(a: *const Body, b: *const Body) bool {
    const box_a = a.worldAabb() orelse return false;
    const box_b = b.worldAabb() orelse return false;
    if (!box_a.overlaps(box_b)) return false;

    const shared: Volume = .{ .aabb = .{
        .min = Vec3.init(
            @max(box_a.min.x, box_b.min.x),
            @max(box_a.min.y, box_b.min.y),
            @max(box_a.min.z, box_b.min.z),
        ),
        .max = Vec3.init(
            @min(box_a.max.x, box_b.max.x),
            @min(box_a.max.y, box_b.max.y),
            @min(box_a.max.z, box_b.max.z),
        ),
    } };

    const range = shapes.latticeRange(a, shared) orelse return false;
    var z = range.min.z;
    while (z <= range.max.z) : (z += 1) {
        var y = range.min.y;
        while (y <= range.max.y) : (y += 1) {
            var x = range.min.x;
            while (x <= range.max.x) : (x += 1) {
                const v = IVec3.init(x, y, z);
                if (!a.grid.isSolid(v)) continue;
                if (b.grid.isSolid(b.worldToVoxel(a.voxelCenterWorld(v)))) return true;
            }
        }
    }
    return false;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

const Fixture = candidates_mod.Fixture;

test "overlap finds the bodies inside a volume and counts their voxels" {
    var f: Fixture = .{};
    defer f.deinit();
    const here = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.zero);
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.init(20, 0, 0));

    var out: [4]Overlap = undefined;
    const box = overlapAabb(&f.bodies, &f.tree, .{ .min = Vec3.splat(-1), .max = Vec3.splat(1) }, .{}, &out);
    try testing.expectEqual(@as(usize, 1), box.items.len);
    try testing.expect(box.items[0].body.eql(here));
    try testing.expectEqual(@as(u32, 64), box.items[0].voxels);

    const sphere = overlapSphere(&f.bodies, &f.tree, Vec3.zero, 0.05, .{}, &out);
    try testing.expectEqual(@as(usize, 1), sphere.items.len);
    try testing.expect(sphere.items[0].voxels > 0);
    try testing.expect(sphere.items[0].voxels < 64);

    const far = overlapSphere(&f.bodies, &f.tree, Vec3.init(0, 100, 0), 1.0, .{}, &out);
    try testing.expectEqual(@as(usize, 0), far.items.len);
}

test "an overlap that does not fit is dropped, not an error" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.zero);
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.init(0.1, 0, 0));

    var out: [1]Overlap = undefined;
    const res = overlapAabb(&f.bodies, &f.tree, .{ .min = Vec3.splat(-2), .max = Vec3.splat(2) }, .{}, &out);
    try testing.expectEqual(@as(usize, 1), res.items.len);
    try testing.expectEqual(@as(u32, 1), res.dropped);
}

test "an overlap never scans a grid's rows" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);

    profile.beginRun(0);
    defer profile.endRun(0);

    var out: [8]Overlap = undefined;
    _ = overlapSphere(&f.bodies, &f.tree, Vec3.zero, 1.0, .{}, &out);

    profile.flushThread();
    try testing.expectEqual(@as(u64, 0), profile.get(.grid_rows_scanned));
}

test "an overlap over the tree lists the same bodies a scan would, in slot order" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.addCluster();

    const box: Body.Aabb = .{ .min = Vec3.init(-0.4, -0.4, -0.4), .max = Vec3.init(1.6, 1.2, 1.4) };
    var expected: [64]Body.Id = undefined;
    var n: usize = 0;
    for (0..f.bodies.slotCount()) |slot| {
        const body = f.bodies.atSlot(slot) orelse continue;
        const world = body.worldAabb() orelse continue;
        if (!box.overlaps(world)) continue;
        if (shapes.countIn(body, .{ .aabb = box }) == 0) continue;
        expected[n] = f.bodies.idAt(slot);
        n += 1;
    }
    try testing.expect(n > 2);

    var out: [64]Overlap = undefined;
    const found_bodies = overlapAabb(&f.bodies, &f.tree, box, .{}, &out);
    try testing.expectEqual(n, found_bodies.items.len);
    for (found_bodies.items, expected[0..n]) |got, want| try testing.expect(got.body.eql(want));
}

test "bodiesOverlap sees a shared voxel and nothing when they are apart" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.zero);
    _ = try f.addBox(.dynamic, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.init(0.1, 0, 0));
    _ = try f.addBox(.dynamic, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.init(20, 0, 0));

    const a = f.bodies.atSlot(0).?;
    try testing.expect(bodiesOverlap(a, f.bodies.atSlot(1).?));
    try testing.expect(!bodiesOverlap(a, f.bodies.atSlot(2).?));
}
