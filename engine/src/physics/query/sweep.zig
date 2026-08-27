//! Shape sweeps against a body registry.
//!
//! A sweep pushes a `shapes.Shape` along a segment and reports the first time of
//! impact, so the distance it returns is one the shape may safely be moved.
//!
//! # Precision
//!
//! At `.body` precision the answer is exact against each body's world bounding
//! box. At `.voxel` precision it is refined in `sweep_step` voxel increments, so
//! it is never late and at worst half a voxel early. Against a rotated body an
//! `.aabb` shape is conservative and a `.sphere` shape stays exact; see
//! `shapes.latticeRange`.
//!
//! Nothing here slides along a surface or resolves a penetration.
//!
//! Units: metres, world space. Allocation: none. Errors: none.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("../../core/config.zig");
const filter_mod = @import("filter.zig");
const math = @import("../../core/math.zig");
const profile = @import("../../core/profile.zig");
const ray_mod = @import("../ray.zig");
const shapes = @import("../shapes.zig");
const Body = @import("../../voxel/Body.zig");
const Bvh = @import("../broadphase/Bvh.zig");
const candidates_mod = @import("candidates.zig");

const Candidates = candidates_mod.Candidates;
const CandidateBuf = candidates_mod.CandidateBuf;
const Filter = filter_mod.Filter;
const Hit = filter_mod.Hit;
const Ray = ray_mod.Ray;
const Shape = shapes.Shape;
const Span = ray_mod.Span;
const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// Samples a voxel-precision sweep takes through one body's bounding box. Past
/// it the sweep reports the bounding-box time of impact, which is early, never
/// late.
const max_sweep_samples: u32 = 4096;

/// Fraction of a voxel a voxel-precision sweep advances between overlap tests.
const sweep_step: f32 = 0.5;

/// First time of impact of `shape` swept from `origin` along `dir`.
///
///   origin:       centre of the shape at the start of the sweep, world metres
///   dir:          sweep direction; distances are multiples of its length
///   max_distance: longest sweep considered, in metres
///
/// The returned `distance` is the distance travelled before the shape first
/// touches something, so moving the shape that far is safe. `point` is on the
/// surface hit and `normal` points out of it.
///
/// Allocation: none. Errors: none.
///
/// Complexity: O(log bodies) box tests, plus at `.voxel` precision up to
/// `max_sweep_samples` overlap tests per body the swept box crosses.
///
/// Thread safety: none.
pub fn sweep(
    bodies: *Body.Map,
    tree: *const Bvh,
    shape: Shape,
    origin: Vec3,
    dir: Vec3,
    max_distance: f32,
    filter: Filter,
) ?Hit {
    const zone = profile.begin(.query);
    defer zone.end();
    profile.count(.queries, 1);
    profile.count(.query_rays, 1);

    const half = shapes.halfExtents(shape);
    const ray: Ray = .{ .origin = origin, .dir = dir, .max_distance = max_distance };

    var buf: CandidateBuf = undefined;
    var best: ?Hit = null;
    var limit = max_distance;
    var it = Candidates.alongRay(bodies, tree, filter, ray, half, &buf);
    while (it.next()) |entry| {
        const grown = shapes.grow(entry.box, half);
        const span = ray_mod.slab(origin, dir, grown.min, grown.max) orelse continue;
        const enter = @max(span.t0, 0);
        if (enter > @min(span.t1, limit)) continue;

        const hit = if (filter.precision == .body)
            boxSweepHit(entry.id, ray, span, enter)
        else
            refineSweep(entry.id, entry.body, shape, ray, enter, @min(span.t1, limit)) orelse continue;

        if (best == null or hit.distance < best.?.distance) {
            best = hit;
            limit = hit.distance;
        }
    }
    return best;
}

/// The hit a bounding-box sweep reports: contact at the box face it entered.
fn boxSweepHit(id: Body.Id, ray: Ray, span: Span, enter: f32) Hit {
    const normal = if (span.t0 > 0)
        ray_mod.faceNormal(span.axis, ray_mod.stepOf(ray.dir))
    else
        ray.dir.normalize().neg();
    return .{
        .body = id,
        .point = ray.origin.add(ray.dir.scale(enter)),
        .normal = normal,
        .distance = enter,
    };
}

/// Advance the shape from `enter` in `sweep_step` voxel increments until it
/// overlaps solid voxels, and report the last position that did not.
///
/// Null when the shape crosses the whole span without touching anything.
fn refineSweep(
    id: Body.Id,
    body: *const Body,
    shape: Shape,
    ray: Ray,
    enter: f32,
    exit: f32,
) ?Hit {
    const stride = config.voxel_size * sweep_step;
    const len = ray.dir.len();
    if (len == 0) return null;
    const advance_t = stride / len;

    var t = enter;
    var samples: u32 = 0;
    while (samples < max_sweep_samples) : (samples += 1) {
        const center = ray.origin.add(ray.dir.scale(t));
        if (shapes.found(body, shapes.shapeAt(shape, center))) |v| {
            const distance = @max(t - advance_t, enter);
            return .{
                .body = id,
                .point = body.voxelCenterWorld(v),
                .normal = exposedNormal(body, v, ray.dir),
                .distance = distance,
                .voxel = v,
                .material = body.grid.at(v),
            };
        }
        if (t >= exit) return null;
        t = @min(t + advance_t, exit);
    }
    return .{
        .body = id,
        .point = ray.origin.add(ray.dir.scale(enter)),
        .normal = ray.dir.normalize().neg(),
        .distance = enter,
    };
}

/// Unit world normal of the air-facing neighbour of `v` that best opposes
/// `dir`. A fully enclosed voxel has no such face and falls back to `-dir`.
fn exposedNormal(body: *const Body, v: IVec3, dir: Vec3) Vec3 {
    const local_dir = body.dirToLocal(dir).normalize();
    var best: ?Vec3 = null;
    var best_dot: f32 = 0;
    for (Body.neighbours) |n| {
        if (body.grid.isSolid(v.add(n))) continue;
        const face = n.toVec3();
        const d = -face.dot(local_dir);
        if (best == null or d > best_dot) {
            best = face;
            best_dot = d;
        }
    }
    const local = best orelse return dir.normalize().neg();
    return body.rot.rotate(local);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const raycast_mod = @import("raycast.zig");

const Fixture = candidates_mod.Fixture;

test "a sweep stops before it touches and the sphere fits through a gap" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.zero);

    const origin = Vec3.init(-10, 0, 0);
    const dir = Vec3.init(1, 0, 0);
    const radius: f32 = 0.25;
    const hit = sweep(&f.bodies, &f.tree, .{ .sphere = radius }, origin, dir, 100, .{}).?;

    const contact = raycast_mod.raycast(&f.bodies, &f.tree, .{ .origin = origin, .dir = dir }, .{}).?;
    try testing.expect(hit.distance <= contact.distance);
    try testing.expect(hit.distance >= contact.distance - radius - config.voxel_size);
    try testing.expect(hit.voxel != null);

    const clear = sweep(&f.bodies, &f.tree, .{ .sphere = radius }, Vec3.init(-10, 50, 0), dir, 100, .{});
    try testing.expect(clear == null);
}

test "a sweep at body precision reports the bounding box and no voxel" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.zero);

    const hit = sweep(
        &f.bodies,
        &f.tree,
        .{ .aabb = Vec3.splat(0.2) },
        Vec3.init(-10, 0, 0),
        Vec3.init(1, 0, 0),
        100,
        .{ .precision = .body },
    ).?;
    try testing.expect(hit.voxel == null);
    try testing.expect(hit.normal.eqlApprox(Vec3.init(-1, 0, 0), 1e-5));
}

test "a sweep never scans a grid's rows" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);

    profile.beginRun(0);
    defer profile.endRun(0);

    _ = sweep(&f.bodies, &f.tree, .{ .sphere = 0.2 }, Vec3.init(-10, 0, 0), Vec3.init(1, 0, 0), 100, .{});

    profile.flushThread();
    try testing.expectEqual(@as(u64, 0), profile.get(.grid_rows_scanned));
}

test "a sweep over the tree agrees with a sweep over every body" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.addCluster();

    var solo: Bvh = .{};
    defer solo.deinit(testing.allocator);

    const origin = Vec3.init(-6, 0.05, 0.05);
    const dir = Vec3.init(1, 0, 0);
    const shape: Shape = .{ .sphere = 0.15 };

    var wanted: ?Hit = null;
    for (0..f.bodies.slotCount()) |slot| {
        f.soloTree(slot, &solo);
        const one = sweep(&f.bodies, &solo, shape, origin, dir, 60, .{}) orelse continue;
        if (wanted == null or one.distance < wanted.?.distance) wanted = one;
    }

    const got = sweep(&f.bodies, &f.tree, shape, origin, dir, 60, .{});
    try testing.expectEqual(wanted == null, got == null);
    try testing.expect(wanted != null);
    try testing.expect(wanted.?.body.eql(got.?.body));
    try testing.expectEqual(wanted.?.distance, got.?.distance);
}
