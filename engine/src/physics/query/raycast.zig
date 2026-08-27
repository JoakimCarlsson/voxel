//! CPU raycasts against a body registry: `raycast` and `raycastAll`.
//!
//! Body-level rejection reads `Body.voxelBounds`, never `Grid.bounds`, so
//! `grid_rows_scanned` stays at zero per query; see AGENTS.md invariant 3.
//! Voxel-level descent is `physics/dda.zig`, which must agree with
//! `raymarch.comp`; see AGENTS.md invariant 19.
//!
//! # Ordering and determinism
//!
//! Candidates are visited in slot order, and a tie in distance goes to the lower
//! slot. `raycastAll` reports hits sorted by ascending distance, ties in slot
//! order. Two runs over the same world return byte-identical results.
//!
//! # When a query is legal
//!
//! Never inside a `World.step` phase; `World`'s wrappers assert it. See
//! AGENTS.md invariant 18.
//!
//! Units: metres, world space. Allocation: none. Errors: none.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("../../core/config.zig");
const dda_mod = @import("../dda.zig");
const filter_mod = @import("filter.zig");
const math = @import("../../core/math.zig");
const profile = @import("../../core/profile.zig");
const ray_mod = @import("../ray.zig");
const Body = @import("../../voxel/Body.zig");
const Bvh = @import("../broadphase/Bvh.zig");
const Chunk = @import("../../voxel/Chunk.zig");
const candidates_mod = @import("candidates.zig");

const Candidates = candidates_mod.Candidates;
const CandidateBuf = candidates_mod.CandidateBuf;
const Filter = filter_mod.Filter;
const Hit = filter_mod.Hit;
const Precision = filter_mod.Precision;
const Ray = ray_mod.Ray;
const Results = filter_mod.Results;
const Vec3 = math.Vec3;

/// Nearest hit along `ray`, or null when it reaches `ray.max_distance` first.
///
///   ray:    origin, direction and range in world metres
///   filter: which bodies may be hit, and how closely to look
///
/// The returned distance is measured from `ray.origin` along `ray.dir`, in
/// multiples of that vector's length. Ties between two bodies at the same
/// distance go to the lower slot.
///
/// Allocation: none. Errors: none.
///
/// Complexity: O(log bodies) bounding-box tests plus, at `.voxel` precision, one
/// mip-skipping DDA through each body the ray's segment crosses.
///
/// Thread safety: none.
pub fn raycast(bodies: *Body.Map, tree: *const Bvh, ray: Ray, filter: Filter) ?Hit {
    const zone = profile.begin(.query);
    defer zone.end();
    profile.count(.queries, 1);
    profile.count(.query_rays, 1);

    var buf: CandidateBuf = undefined;
    var best: ?Hit = null;
    var limit = ray.max_distance;
    var it = Candidates.alongRay(bodies, tree, filter, ray, Vec3.zero, &buf);
    while (it.next()) |entry| {
        const hit = castBody(entry.id, entry.body, ray, limit, filter.precision) orelse continue;
        if (best == null or hit.distance < best.?.distance) {
            best = hit;
            limit = hit.distance;
        }
    }
    return best;
}

/// Every hit along `ray`, nearest first, written into `out`.
///
///   out: caller storage; the returned `items` is its written prefix
///
/// At most one hit per body: the nearest, the same one `raycast` would report.
/// Sorted by ascending distance, ties in slot order. When more bodies are hit
/// than `out` holds, the farthest are dropped and counted in `Results.dropped`,
/// which is not an error.
///
/// Allocation: none. Errors: none.
///
/// Complexity: `raycast`'s, plus an insertion sort into `out`, so O(hits *
/// out.len) in the worst case.
///
/// Thread safety: none.
pub fn raycastAll(
    bodies: *Body.Map,
    tree: *const Bvh,
    ray: Ray,
    filter: Filter,
    out: []Hit,
) Results(Hit) {
    const zone = profile.begin(.query);
    defer zone.end();
    profile.count(.queries, 1);
    profile.count(.query_rays, 1);

    var buf: CandidateBuf = undefined;
    var len: usize = 0;
    var dropped: u32 = 0;
    var it = Candidates.alongRay(bodies, tree, filter, ray, Vec3.zero, &buf);
    while (it.next()) |entry| {
        const hit = castBody(entry.id, entry.body, ray, ray.max_distance, filter.precision) orelse continue;
        len = insertSorted(out, len, hit, &dropped);
    }
    profile.count(.query_results_dropped, dropped);
    return .{ .items = out[0..len], .dropped = dropped };
}

/// Insert `hit` into the sorted prefix `out[0..len]` and return the new length.
///
/// Later arrivals sort after equal-distance earlier ones, and candidates arrive
/// in slot order, so ties stay in slot order. A hit that does not fit is
/// dropped and counted; when `out` is full the farthest entry loses, so the
/// slice always holds the nearest hits it can.
fn insertSorted(out: []Hit, len: usize, hit: Hit, dropped: *u32) usize {
    if (out.len == 0) {
        dropped.* += 1;
        return 0;
    }
    var at: usize = len;
    while (at > 0 and out[at - 1].distance > hit.distance) : (at -= 1) {}
    if (at >= out.len) {
        dropped.* += 1;
        return len;
    }
    const end = @min(len, out.len - 1);
    var i: usize = end;
    while (i > at) : (i -= 1) out[i] = out[i - 1];
    out[at] = hit;
    if (len >= out.len) {
        dropped.* += 1;
        return out.len;
    }
    return len + 1;
}

/// Nearest hit on one body, or null when the ray misses it.
///
/// `limit` bounds the search the way `Ray.max_distance` does, so `raycast` can
/// shrink it as it finds closer hits.
pub fn castBody(id: Body.Id, body: *const Body, ray: Ray, limit: f32, precision: Precision) ?Hit {
    const bounds = body.voxelBounds() orelse return null;

    const o = body.worldToLocal(ray.origin).scale(1.0 / config.voxel_size);
    const d = body.dirToLocal(ray.dir);
    const lo = Vec3.init(
        @floatFromInt(bounds.min.x),
        @floatFromInt(bounds.min.y),
        @floatFromInt(bounds.min.z),
    );
    const hi = Vec3.init(
        @floatFromInt(bounds.max.x + 1),
        @floatFromInt(bounds.max.y + 1),
        @floatFromInt(bounds.max.z + 1),
    );

    const span = ray_mod.slab(o, d, lo, hi) orelse return null;
    const enter = @max(span.t0, 0);
    const exit = @min(span.t1, limit / config.voxel_size);
    if (enter > exit) return null;

    if (precision == .body) {
        const normal = if (span.t0 > 0)
            body.rot.rotate(ray_mod.faceNormal(span.axis, ray_mod.stepOf(d)))
        else
            ray.dir.normalize().neg();
        return .{
            .body = id,
            .point = ray.origin.add(ray.dir.scale(enter * config.voxel_size)),
            .normal = normal,
            .distance = enter * config.voxel_size,
        };
    }
    return march(
        id,
        body,
        ray,
        o,
        d,
        enter,
        exit,
        if (span.t0 >= 0) span.axis else ray_mod.dominantAxis(d),
    );
}

/// Walk the voxel lattice from `enter` to `exit`, skipping absent chunks and
/// empty mip blocks whole.
///
///   o, d: the ray in the body's voxel lattice, `d` still world-unit length
///
/// `entry_axis` is the face the ray crossed to get in, and is the normal a hit
/// in the very first cell reports; a ray starting inside the bounds passes its
/// dominant axis instead.
///
/// Mirrors `traceBody` in `raymarch.comp`; see AGENTS.md invariant 19.
fn march(
    id: Body.Id,
    body: *const Body,
    ray: Ray,
    o: Vec3,
    d: Vec3,
    enter: f32,
    exit: f32,
    entry_axis: u2,
) ?Hit {
    const step = ray_mod.stepOf(d);
    const delta = dda_mod.deltaOf(d);
    var dda = dda_mod.seed(o, d, step, delta, enter, entry_axis);

    var steps: u32 = 0;
    while (steps < dda_mod.max_steps) : (steps += 1) {
        if (dda.t > exit) return null;
        profile.countFine(.query_dda_steps, 1);

        const coord = Chunk.chunkCoord(dda.cell);
        const local = Chunk.localCoord(dda.cell);
        const chunk = body.grid.chunkAt(coord);

        if (dda_mod.emptyRegionAt(chunk, coord, local)) |region| {
            switch (dda_mod.jumpPast(&dda, region, o, d, exit)) {
                .beyond => return null,
                .stalled => if (!dda_mod.advance(&dda)) return null,
                .reseeded => {},
            }
            continue;
        }

        if (chunk.?.isSolid(local)) {
            const normal = ray_mod.faceNormal(dda.axis, step);
            const distance = dda.t * config.voxel_size;
            return .{
                .body = id,
                .point = ray.origin.add(ray.dir.scale(distance)),
                .normal = body.rot.rotate(normal),
                .distance = distance,
                .voxel = dda.cell,
                .material = chunk.?.get(local),
            };
        }

        if (!dda_mod.advance(&dda)) return null;
    }
    return null;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("../../voxel/material.zig");
const edit = @import("../../voxel/edit.zig");

const Fixture = candidates_mod.Fixture;
const IVec3 = math.IVec3;

/// A ray pointing along +X from well outside the fixtures' geometry.
fn alongX(y: f32, z: f32) Ray {
    return .{ .origin = Vec3.init(-10, y, z), .dir = Vec3.init(1, 0, 0) };
}

test "a raycast reports the voxel and material it hit" {
    var f: Fixture = .{};
    defer f.deinit();
    const id = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);

    const hit = raycast(&f.bodies, &f.tree, alongX(0, 0), .{}).?;
    try testing.expect(hit.body.eql(id));
    try testing.expect(hit.voxel != null);
    try testing.expectEqual(material.concrete, hit.material);
    try testing.expect(hit.normal.eqlApprox(Vec3.init(-1, 0, 0), 1e-5));
    try testing.expect(hit.distance > 9.0 and hit.distance < 10.0);
    try testing.expect(hit.point.eqlApprox(Vec3.init(-10 + hit.distance, 0, 0), 1e-4));
}

test "a raycast into empty space misses" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);

    try testing.expect(raycast(&f.bodies, &f.tree, alongX(50, 0), .{}) == null);
}

test "max_distance stops a raycast short of the body" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);

    var ray = alongX(0, 0);
    ray.max_distance = 5;
    try testing.expect(raycast(&f.bodies, &f.tree, ray, .{}) == null);
    ray.max_distance = 50;
    try testing.expect(raycast(&f.bodies, &f.tree, ray, .{}) != null);
}

test "body precision costs no lattice steps and still reports a hit" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);

    profile.beginRun(0);
    defer profile.endRun(0);

    const cheap = raycast(&f.bodies, &f.tree, alongX(0, 0), .{ .precision = .body }).?;
    profile.flushThread();
    try testing.expect(cheap.voxel == null);
    try testing.expectEqual(material.air, cheap.material);
    try testing.expectEqual(@as(u64, 0), profile.get(.query_dda_steps));

    const full = raycast(&f.bodies, &f.tree, alongX(0, 0), .{}).?;
    profile.flushThread();
    try testing.expect(full.voxel != null);
    if (profile.fine) try testing.expect(profile.get(.query_dda_steps) > 0);
    try testing.expect(cheap.distance <= full.distance);
}

test "a raycast never scans a grid's rows" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);
    _ = try f.addBox(.dynamic, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.init(4, 0, 0));

    profile.beginRun(0);
    defer profile.endRun(0);

    var hits: [8]Hit = undefined;
    _ = raycast(&f.bodies, &f.tree, alongX(0, 0), .{});
    _ = raycastAll(&f.bodies, &f.tree, alongX(0, 0), .{}, &hits);

    profile.flushThread();
    try testing.expectEqual(@as(u64, 0), profile.get(.grid_rows_scanned));
}

test "the layer mask, the kind set and the ignored body all filter" {
    var f: Fixture = .{};
    defer f.deinit();
    const near = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.zero);
    const far = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.init(5, 0, 0));
    f.bodies.get(near).?.layer = 0b01;
    f.bodies.get(far).?.layer = 0b10;

    try testing.expect(raycast(&f.bodies, &f.tree, alongX(0, 0), .{}).?.body.eql(near));
    try testing.expect(raycast(&f.bodies, &f.tree, alongX(0, 0), .{ .mask = 0b10 }).?.body.eql(far));
    try testing.expect(raycast(&f.bodies, &f.tree, alongX(0, 0), .{ .ignore = near }).?.body.eql(far));
    try testing.expect(raycast(&f.bodies, &f.tree, alongX(0, 0), .{ .mask = 0b100 }) == null);

    f.bodies.get(near).?.kind = .sensor;
    try testing.expect(raycast(&f.bodies, &f.tree, alongX(0, 0), .{}).?.body.eql(far));
    try testing.expect(raycast(&f.bodies, &f.tree, alongX(0, 0), .{ .kinds = .sensors }).?.body.eql(near));
}

test "raycastAll sorts by distance and reports what did not fit" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.init(6, 0, 0));
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.zero);
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.init(3, 0, 0));

    var hits: [4]Hit = undefined;
    const all = raycastAll(&f.bodies, &f.tree, alongX(0, 0), .{}, &hits);
    try testing.expectEqual(@as(usize, 3), all.items.len);
    try testing.expectEqual(@as(u32, 0), all.dropped);
    try testing.expect(all.items[0].distance <= all.items[1].distance);
    try testing.expect(all.items[1].distance <= all.items[2].distance);

    var one: [1]Hit = undefined;
    const clipped = raycastAll(&f.bodies, &f.tree, alongX(0, 0), .{}, &one);
    try testing.expectEqual(@as(usize, 1), clipped.items.len);
    try testing.expectEqual(@as(u32, 2), clipped.dropped);
    try testing.expectApproxEqAbs(all.items[0].distance, clipped.items[0].distance, 1e-6);
}

test "raycast and raycastAll agree on the nearest hit" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.init(6, 0, 0));
    _ = try f.addBox(.dynamic, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.zero);

    var hits: [4]Hit = undefined;
    const all = raycastAll(&f.bodies, &f.tree, alongX(0, 0), .{}, &hits);
    const one = raycast(&f.bodies, &f.tree, alongX(0, 0), .{}).?;
    try testing.expect(all.items[0].body.eql(one.body));
    try testing.expectEqual(all.items[0].distance, one.distance);
}

test "an empty output slice drops everything without writing" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.zero);

    var none: [0]Hit = undefined;
    const res = raycastAll(&f.bodies, &f.tree, alongX(0, 0), .{}, &none);
    try testing.expectEqual(@as(usize, 0), res.items.len);
    try testing.expectEqual(@as(u32, 1), res.dropped);
}

test "a rotated body is hit where its voxels actually are" {
    var f: Fixture = .{};
    defer f.deinit();
    const id = try f.addBox(.dynamic, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);
    f.bodies.get(id).?.rot = math.Quat.fromAxisAngle(Vec3.init(0, 1, 0), 0.7);
    f.index();

    const hit = raycast(&f.bodies, &f.tree, alongX(0, 0), .{}).?;
    const body = f.bodies.get(id).?;
    try testing.expect(body.grid.isSolid(hit.voxel.?));
    try testing.expect(body.voxelCenterWorld(hit.voxel.?).sub(hit.point).len() < config.voxel_size);
}

test "the same query on the same world returns identical results twice" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);
    const spin = try f.addBox(.dynamic, IVec3.init(0, 0, 0), IVec3.init(4, 4, 4), Vec3.init(-3, 0.2, 0.1));
    f.bodies.get(spin).?.rot = math.Quat.fromAxisAngle(Vec3.init(0.3, 1, -0.2), 1.1);
    f.index();

    var a: [8]Hit = undefined;
    var b: [8]Hit = undefined;
    const first = raycastAll(&f.bodies, &f.tree, alongX(0.05, 0.05), .{}, &a);
    const second = raycastAll(&f.bodies, &f.tree, alongX(0.05, 0.05), .{}, &b);
    try testing.expectEqual(first.items.len, second.items.len);
    for (first.items, second.items) |x, y| {
        try testing.expectEqualSlices(u8, std.mem.asBytes(&x), std.mem.asBytes(&y));
    }
}

test "a ray that starts inside a body hits it at zero distance" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);

    const hit = raycast(&f.bodies, &f.tree, .{ .origin = Vec3.zero, .dir = Vec3.init(1, 0, 0) }, .{}).?;
    try testing.expectApproxEqAbs(@as(f32, 0), hit.distance, config.voxel_size);
}

test "a hollow shell is entered and left without a hit when the ray misses its walls" {
    var f: Fixture = .{};
    defer f.deinit();
    var body = Body.init(&f.pool, .static);
    _ = try edit.fillBoxShell(testing.allocator, &body, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), 1, material.concrete);
    _ = body.grid.clear(IVec3.init(0, 5, 5));
    _ = body.grid.clear(IVec3.init(9, 5, 5));
    try body.refresh(testing.allocator);
    _ = try f.bodies.add(testing.allocator, body);
    f.index();

    const center = f.bodies.atSlot(0).?.voxelCenterWorld(IVec3.init(0, 5, 5));
    const ray: Ray = .{ .origin = Vec3.init(-10, center.y, center.z), .dir = Vec3.init(1, 0, 0) };
    try testing.expect(raycast(&f.bodies, &f.tree, ray, .{}) == null);
}

test "the tree broadphase returns what a scan over every body returns" {
    var f: Fixture = .{};
    defer f.deinit();
    try f.addCluster();

    var solo: Bvh = .{};
    defer solo.deinit(testing.allocator);

    var i: i32 = -12;
    while (i <= 12) : (i += 1) {
        const t = @as(f32, @floatFromInt(i)) * 0.11;
        const ray: Ray = .{
            .origin = Vec3.init(-6, 0.4 + t, 0.3 - t * 0.5),
            .dir = Vec3.init(1, t * 0.08, t * 0.05).normalize(),
            .max_distance = 60,
        };

        var wanted: ?Hit = null;
        for (0..f.bodies.slotCount()) |slot| {
            f.soloTree(slot, &solo);
            const one = raycast(&f.bodies, &solo, ray, .{}) orelse continue;
            if (wanted == null or one.distance < wanted.?.distance) wanted = one;
        }

        const got = raycast(&f.bodies, &f.tree, ray, .{});
        try testing.expectEqual(wanted == null, got == null);
        if (wanted) |w| {
            try testing.expect(w.body.eql(got.?.body));
            try testing.expectEqual(w.distance, got.?.distance);
            try testing.expectEqual(w.voxel, got.?.voxel);
            try testing.expectEqual(w.point, got.?.point);
            try testing.expectEqual(w.normal, got.?.normal);
        }
    }
}
