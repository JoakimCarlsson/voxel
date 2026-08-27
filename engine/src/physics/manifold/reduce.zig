//! Coalescing a frame's per-voxel contacts into per-plane manifolds.
//!
//! Two contacts share a plane when their normals agree to
//! `config.manifold_normal_cos` and their plane offsets to
//! `config.manifold_plane_tolerance`. Each group emits one manifold holding at
//! most `max_manifold_points` of its contacts, chosen by `select.zig` and warm
//! started from `Cache`.
//!
//! A pair's contacts are consecutive in the raw list, so pairs are found by
//! scanning runs of equal handles; a pair arriving split across runs is reduced
//! run by run.
//!
//! Grouping order, selection and output order follow from the contact data
//! alone: identical input gives identical output.
//!
//! A group of at most `max_manifold_points` contacts, and a contact that matched
//! no group once its pair held `max_planes_per_pair` of them, keep every point
//! and are counted in `Reduction.unreduced`.
//!
//! Allocation: none, given `Manifolds.reserve`. Errors: none.
//!
//! Complexity: O(contacts * planes per pair) to group, plus four scans of each
//! group to select.
//!
//! Thread safety: single-threaded.
const std = @import("std");
const config = @import("../../core/config.zig");
const manifold = @import("manifold.zig");
const math = @import("../../core/math.zig");
const profile = @import("../../core/profile.zig");
const select = @import("select.zig");
const Cache = @import("Cache.zig");
const Contact = @import("../narrowphase/Contact.zig");

const Manifolds = manifold.Manifolds;
const Plane = manifold.Plane;
const Reduction = manifold.Reduction;
const Vec3 = math.Vec3;
const max_manifold_points = manifold.max_manifold_points;
const max_planes_per_pair = manifold.max_planes_per_pair;
const no_plane = manifold.no_plane;

/// Coalesce a frame's per-voxel contacts into per-plane manifolds.
///
///   raw:   this frame's contacts, from the narrowphase; read, never written
///   out:   cleared and refilled; `out.points` is what the solver is given
///   cache: the previous frame's impulses; warm starts the points kept
///
/// Manifolds past `config.budget.manifolds` and points past
/// `config.budget.manifold_points` are dropped and counted, per AGENTS.md
/// invariant 4.
pub fn reduce(raw: *const Contact.List, out: *Manifolds, cache: *const Cache) Reduction {
    const zone = profile.begin(.reduce);
    defer zone.end();

    out.items.clearRetainingCapacity();
    out.points.clearRetainingCapacity();
    out.plane_of.clearRetainingCapacity();
    out.plane_of.appendNTimesAssumeCapacity(no_plane, raw.len);

    var stats: Reduction = .{};
    const slice = raw.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);

    var i: usize = 0;
    while (i < raw.len) {
        var j = i + 1;
        while (j < raw.len and a_ids[j].eql(a_ids[i]) and b_ids[j].eql(b_ids[i])) : (j += 1) {}
        reducePair(slice, i, j, out, cache, &stats);
        i = j;
    }
    return stats;
}

/// Reduce the contacts of one body pair, occupying raw indices `[from, to)`.
///
/// Groups them by plane in first-appearance order, emits one manifold per
/// plane, then emits each contact that matched no plane as a manifold of its
/// own.
fn reducePair(
    slice: Contact.List.Slice,
    from: usize,
    to: usize,
    out: *Manifolds,
    cache: *const Cache,
    stats: *Reduction,
) void {
    const normals = slice.items(.normal);
    const points = slice.items(.point);
    const seps = slice.items(.separation);

    var planes: [max_planes_per_pair]Plane = undefined;
    var plane_count: usize = 0;

    for (from..to) |i| {
        const plane = planeOfContact(normals[i], points[i], seps[i]);
        var found: u8 = no_plane;
        for (planes[0..plane_count], 0..) |p, k| {
            if (p.normal.dot(plane.normal) < config.manifold_normal_cos) continue;
            if (@abs(p.offset - plane.offset) > config.manifold_plane_tolerance) continue;
            found = @intCast(k);
            break;
        }
        if (found == no_plane and plane_count < max_planes_per_pair) {
            planes[plane_count] = plane;
            found = @intCast(plane_count);
            plane_count += 1;
        }
        out.plane_of.items[i] = found;
    }

    for (0..plane_count) |k| {
        out.group.clearRetainingCapacity();
        for (from..to) |i| {
            if (out.plane_of.items[i] == @as(u8, @intCast(k))) out.group.appendAssumeCapacity(@intCast(i));
        }
        emitManifold(slice, out, cache, stats, planes[k], out.group.items);
    }

    for (from..to) |i| {
        if (out.plane_of.items[i] != no_plane) continue;
        out.group.clearRetainingCapacity();
        out.group.appendAssumeCapacity(@intCast(i));
        emitManifold(slice, out, cache, stats, planeOfContact(normals[i], points[i], seps[i]), out.group.items);
    }
}

/// Select `group`'s points, warm start them, and append them as one manifold.
///
/// Records a budget overrun in `stats` and appends nothing rather than failing,
/// per AGENTS.md invariant 4.
fn emitManifold(
    slice: Contact.List.Slice,
    out: *Manifolds,
    cache: *const Cache,
    stats: *Reduction,
    plane: Plane,
    group: []const u32,
) void {
    if (group.len == 0) return;
    var chosen: [max_manifold_points]u32 = undefined;
    const kept = select.selectPoints(
        group,
        slice.items(.point),
        slice.items(.separation),
        slice.items(.id),
        plane.normal,
        &chosen,
    );

    if (out.items.items.len >= config.budget.manifolds) {
        stats.manifolds_dropped += 1;
        stats.points_dropped += kept;
        return;
    }

    const first: u32 = @intCast(out.points.len);
    var added: u32 = 0;
    for (chosen[0..kept]) |g| {
        if (out.points.len >= config.budget.manifold_points) {
            stats.points_dropped += 1;
            continue;
        }
        var point = slice.get(g);
        if (cache.lookup(point.id)) |warm| {
            point.normal_impulse = warm.normal;
            point.tangent_impulse = warm.tangent;
            stats.warm_started += 1;
        }
        out.points.appendAssumeCapacity(point);
        added += 1;
    }
    if (added == 0) {
        stats.manifolds_dropped += 1;
        return;
    }

    out.items.appendAssumeCapacity(.{
        .a = slice.items(.a)[group[0]],
        .b = slice.items(.b)[group[0]],
        .normal = plane.normal,
        .offset = plane.offset,
        .first = first,
        .count = added,
        .candidates = @intCast(group.len),
    });
    stats.manifolds += 1;
    stats.points += added;
    if (group.len <= max_manifold_points) stats.unreduced += added;
}

/// The plane a contact lies on: its normal, and the offset along that normal of
/// the surface the bodies meet at, in metres.
///
/// The offset is measured to the contact point, so it sits one `voxelExtent`
/// short of the other body's face. That is a constant for a given pair and
/// axis, so two contacts on one face agree.
fn planeOfContact(normal: Vec3, point: Vec3, separation: f32) Plane {
    return .{ .normal = normal, .offset = point.dot(normal) - separation };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("../../voxel/material.zig");
const narrowphase = @import("../narrowphase/narrowphase.zig");
const edit = @import("../../voxel/edit.zig");
const Body = @import("../../voxel/Body.zig");

const IVec3 = math.IVec3;
const Manifold = manifold.Manifold;
const PointId = Contact.PointId;
const handle = Contact.handle;
const synthetic = Contact.synthetic;

/// A narrowphase fixture plus the storage one reduction needs, so a test can
/// run a whole frame -- generate, then reduce -- against real bodies.
const Fixture = struct {
    n: narrowphase.Fixture = .{},
    manifolds: Manifolds = .empty,
    cache: Cache = .{},

    fn deinit(self: *Fixture, gpa: std.mem.Allocator) void {
        self.n.deinit(gpa);
        self.manifolds.deinit(gpa);
        self.cache.deinit(gpa);
    }

    /// Generate this frame's contacts, then reduce them into `manifolds`.
    fn frame(self: *Fixture, gpa: std.mem.Allocator) !Reduction {
        _ = try self.n.run(gpa);
        try self.manifolds.reserve(gpa);
        return reduce(&self.n.contacts, &self.manifolds, &self.cache);
    }

    /// One frame, with the previous frame's impulses captured first so the next
    /// reduction warm starts from them.
    fn frameWarm(self: *Fixture, gpa: std.mem.Allocator) !Reduction {
        try self.cache.capture(gpa, &self.manifolds.points);
        return self.frame(gpa);
    }

    /// The identities of every manifold point, in order.
    fn pointIds(self: *Fixture, out: *std.ArrayList(PointId), gpa: std.mem.Allocator) !void {
        out.clearRetainingCapacity();
        for (self.manifolds.points.slice().items(.id)) |id| try out.append(gpa, id);
    }
};

test "a flat resting face reduces to the four corners of its patch" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.n.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.n.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    const r = try f.frame(gpa);
    try testing.expectEqual(@as(usize, 9), f.n.contacts.len);
    try testing.expectEqual(@as(u32, 1), r.manifolds);
    try testing.expectEqual(@as(u32, 4), r.points);
    try testing.expectEqual(@as(u32, 0), r.unreduced);
    try testing.expectEqual(@as(u32, 9), f.manifolds.items.items[0].candidates);

    const points = f.manifolds.points.slice().items(.point);
    var min_x = points[0].x;
    var max_x = points[0].x;
    var min_z = points[0].z;
    var max_z = points[0].z;
    for (points) |p| {
        min_x = @min(min_x, p.x);
        max_x = @max(max_x, p.x);
        min_z = @min(min_z, p.z);
        max_z = @max(max_z, p.z);
    }
    for (points) |p| {
        try testing.expect(p.x == min_x or p.x == max_x);
        try testing.expect(p.z == min_z or p.z == max_z);
    }
    try testing.expectApproxEqAbs(config.voxel_size * 2, max_x - min_x, 1e-6);
    try testing.expectApproxEqAbs(config.voxel_size * 2, max_z - min_z, 1e-6);
}

test "a manifold's points keep the contact list's order" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.n.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(3, 3, 3));
    f.n.bodies.get(box).?.pos = Vec3.init(1.0, 0.38, 1.0);

    _ = try f.frame(gpa);
    const raw = f.n.contacts.slice().items(.point);
    const kept = f.manifolds.points.slice().items(.point);
    try testing.expect(kept.len > 1);

    var at: usize = 0;
    for (kept) |k| {
        while (at < raw.len and !raw[at].eqlApprox(k, 0)) at += 1;
        try testing.expect(at < raw.len);
        at += 1;
    }
}

test "two faces of one body are two manifolds" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    var corner = Body.init(&f.n.pool, .static);
    _ = try edit.fillBox(gpa, &corner, IVec3.init(0, 0, 0), IVec3.init(19, 1, 19), material.concrete);
    _ = try edit.fillBox(gpa, &corner, IVec3.init(0, 2, 0), IVec3.init(1, 9, 19), material.concrete);
    try corner.refresh(gpa);
    _ = try f.n.bodies.add(gpa, corner);

    const box = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.n.bodies.get(box).?.pos = Vec3.init(0.33, 0.33, 1.0);

    const r = try f.frame(gpa);
    try testing.expectEqual(@as(u32, 2), r.manifolds);
    const a = f.manifolds.items.items[0].normal;
    const b = f.manifolds.items.items[1].normal;
    try testing.expect(a.dot(b) < config.manifold_normal_cos);
}

test "contacts a voxel apart on one normal are two planes" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);
    try f.manifolds.reserve(gpa);

    const up = Vec3.init(0, 1, 0);
    const a = handle(1);
    const b = handle(2);
    for (0..6) |i| {
        const x = @as(f32, @floatFromInt(i)) * config.voxel_size;
        const high = i < 3;
        const y: f32 = if (high) 1.0 else 1.0 - config.voxel_size;
        try f.n.contacts.append(gpa, synthetic(a, b, IVec3.init(@intCast(i), 0, 0), Vec3.init(x, y, 0), up, -0.001));
    }

    const r = reduce(&f.n.contacts, &f.manifolds, &f.cache);
    try testing.expectEqual(@as(u32, 2), r.manifolds);
    try testing.expectEqual(@as(u32, 6), r.points);
    try testing.expectEqual(@as(u32, 6), r.unreduced);
}

test "a plane group too small to reduce keeps every point and is counted" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);
    try f.manifolds.reserve(gpa);

    const up = Vec3.init(0, 1, 0);
    for (0..3) |i| {
        const x = @as(f32, @floatFromInt(i)) * config.voxel_size;
        try f.n.contacts.append(gpa, synthetic(handle(1), handle(2), IVec3.init(@intCast(i), 0, 0), Vec3.init(x, 1.0, 0), up, -0.001));
    }

    const r = reduce(&f.n.contacts, &f.manifolds, &f.cache);
    try testing.expectEqual(@as(u32, 1), r.manifolds);
    try testing.expectEqual(@as(u32, 3), r.points);
    try testing.expectEqual(@as(u32, 3), r.unreduced);
}

test "reduction gives the same manifolds every run" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.n.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    var i: i32 = 0;
    while (i < 4) : (i += 1) {
        const id = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
        f.n.bodies.get(id).?.pos = Vec3.init(@as(f32, @floatFromInt(i)) * 0.31 + 1.0, 0.33, 1.0);
    }

    const first = try f.frame(gpa);
    var ids: std.ArrayList(PointId) = .empty;
    defer ids.deinit(gpa);
    try f.pointIds(&ids, gpa);
    var manifolds: std.ArrayList(Manifold) = .empty;
    defer manifolds.deinit(gpa);
    try manifolds.appendSlice(gpa, f.manifolds.items.items);

    for (0..4) |_| {
        const again = reduce(&f.n.contacts, &f.manifolds, &f.cache);
        try testing.expectEqual(first.manifolds, again.manifolds);
        try testing.expectEqual(first.points, again.points);
        try testing.expectEqual(first.unreduced, again.unreduced);
        try testing.expectEqualSlices(
            u8,
            std.mem.sliceAsBytes(manifolds.items),
            std.mem.sliceAsBytes(f.manifolds.items.items),
        );
        const now = f.manifolds.points.slice().items(.id);
        for (ids.items, now) |before, after| try testing.expect(std.meta.eql(before, after));
    }
}

test "a manifold point keeps its identity through a slow slide" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.n.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.n.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    _ = try f.frame(gpa);
    var before: std.ArrayList(PointId) = .empty;
    defer before.deinit(gpa);
    try f.pointIds(&before, gpa);
    try testing.expectEqual(@as(usize, 4), before.items.len);

    for (0..4) |_| {
        f.n.bodies.get(box).?.pos.x += config.voxel_size * 0.1;
        _ = try f.frame(gpa);
        const now = f.manifolds.points.slice().items(.id);
        try testing.expectEqual(before.items.len, now.len);
        for (before.items, now) |a, b| try testing.expect(std.meta.eql(a, b));
    }
}

test "a manifold point keeps its identity across a wake" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.n.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.n.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    _ = try f.frame(gpa);
    var before: std.ArrayList(PointId) = .empty;
    defer before.deinit(gpa);
    try f.pointIds(&before, gpa);
    try testing.expect(before.items.len > 0);

    f.n.bodies.get(box).?.asleep = true;
    const asleep = try f.frame(gpa);
    try testing.expectEqual(@as(u32, 0), asleep.points);

    f.n.bodies.get(box).?.wake();
    _ = try f.frame(gpa);
    const now = f.manifolds.points.slice().items(.id);
    try testing.expectEqual(before.items.len, now.len);
    for (before.items, now) |a, b| try testing.expect(std.meta.eql(a, b));
}

test "destroying a voxel beside the patch leaves the manifold's identities alone" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const floor = try f.n.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.n.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    _ = try f.frame(gpa);
    var before: std.ArrayList(PointId) = .empty;
    defer before.deinit(gpa);
    try f.pointIds(&before, gpa);
    try testing.expectEqual(@as(usize, 4), before.items.len);

    const beside = f.n.bodies.get(floor).?.worldToVoxel(Vec3.init(1.0 + config.voxel_size * 4, 0.15, 1.0));
    _ = try edit.fillBox(gpa, f.n.bodies.get(floor).?, beside, beside, material.air);
    try f.n.bodies.get(floor).?.refresh(gpa);

    _ = try f.frame(gpa);
    const now = f.manifolds.points.slice().items(.id);
    try testing.expectEqual(before.items.len, now.len);
    for (before.items, now) |a, b| try testing.expect(std.meta.eql(a, b));
}

test "a kept point warm starts from the previous frame" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.n.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.n.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    const cold = try f.frame(gpa);
    try testing.expectEqual(@as(u32, 0), cold.warm_started);

    for (f.manifolds.points.slice().items(.normal_impulse)) |*p| p.* = 7.5;

    const warm = try f.frameWarm(gpa);
    try testing.expectEqual(warm.points, warm.warm_started);
    for (f.manifolds.points.slice().items(.normal_impulse)) |p| {
        try testing.expectEqual(@as(f32, 7.5), p);
    }
}

test "a body with a new handle starts cold" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.n.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.n.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    _ = try f.frame(gpa);
    for (f.manifolds.points.slice().items(.normal_impulse)) |*p| p.* = 7.5;
    try f.cache.capture(gpa, &f.manifolds.points);

    const fragment = try f.n.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.n.bodies.get(fragment).?.pos = f.n.bodies.get(box).?.pos;
    var old = f.n.bodies.remove(gpa, box).?;
    old.deinit(gpa);

    const after = try f.frame(gpa);
    try testing.expect(after.points > 0);
    try testing.expectEqual(@as(u32, 0), after.warm_started);
}

test "manifolds past the budget are dropped and counted" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);
    try f.manifolds.reserve(gpa);

    const up = Vec3.init(0, 1, 0);
    const pairs = config.budget.manifolds + 4;
    try f.n.contacts.ensureTotalCapacity(gpa, pairs);
    for (0..pairs) |i| {
        const a = handle(@intCast(i % 4096));
        const b = handle(@intCast(4096 + i / 4096));
        f.n.contacts.appendAssumeCapacity(synthetic(a, b, IVec3.init(@intCast(i), 0, 0), Vec3.init(0, 1, 0), up, -0.001));
    }

    const r = reduce(&f.n.contacts, &f.manifolds, &f.cache);
    try testing.expectEqual(config.budget.manifolds, r.manifolds);
    try testing.expectEqual(@as(u32, 4), r.manifolds_dropped);
    try testing.expectEqual(@as(u32, 4), r.points_dropped);
}

test "manifold points past the budget are dropped and counted" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);
    try f.manifolds.reserve(gpa);

    const up = Vec3.init(0, 1, 0);
    const groups = config.budget.manifold_points / max_manifold_points + 2;
    try testing.expect(groups < config.budget.manifolds);
    try f.n.contacts.ensureTotalCapacity(gpa, groups * 5);
    for (0..groups) |g| {
        const a = handle(@intCast(g % 4096));
        const b = handle(@intCast(4096 + g / 4096));
        for (0..5) |k| {
            const at = Vec3.init(@floatFromInt(k), 1.0, @floatFromInt(k % 2));
            f.n.contacts.appendAssumeCapacity(synthetic(a, b, IVec3.init(@intCast(k), 0, 0), at, up, -0.001));
        }
    }

    const r = reduce(&f.n.contacts, &f.manifolds, &f.cache);
    try testing.expectEqual(@as(u32, config.budget.manifold_points), r.points);
    try testing.expectEqual(@as(u32, 8), r.points_dropped);
    try testing.expectEqual(@as(u32, 2), r.manifolds_dropped);
}
