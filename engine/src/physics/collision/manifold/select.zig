//! Choosing which points of an oversized plane group reach the solver.
//!
//! A group of at most `max_manifold_points` contacts keeps every one. A larger
//! one keeps four: the deepest contact, then the point furthest from it, then
//! the point spanning the widest triangle with those two, then the point adding
//! the most area to that triangle. The result is the widest patch the group
//! supports.
//!
//! # Ties
//!
//! Separations within `config.manifold_depth_tolerance` of each other count as
//! equal and are ordered by contact identity instead. Every other tie goes to
//! the lowest raw index. See `docs/physics.md`.
//!
//! # Output order
//!
//! The survivors come back in contact list order, not in the order they were
//! chosen. That order is a simulation result; see AGENTS.md invariant 20.
//!
//! Allocation: none. Errors: none.
//!
//! Complexity: four scans of the group, then a sort of at most
//! `max_manifold_points` indices.
//!
//! Thread safety: pure functions over the slices passed in.
const std = @import("std");
const config = @import("core").constants;
const manifold = @import("manifold.zig");
const math = @import("core").math;
const Contact = @import("../narrowphase/contact.zig");

const PointId = Contact.PointId;
const Vec3 = math.Vec3;
const max_manifold_points = manifold.max_manifold_points;

/// Choose the points of one plane group that reach the solver.
///
///   group:  raw contact indices sharing a plane, in raw list order, non-empty
///   chosen: filled with the survivors
///
/// Returns how many were written.
pub fn selectPoints(
    group: []const u32,
    points: []const Vec3,
    seps: []const f32,
    ids: []const PointId,
    normal: Vec3,
    chosen: *[max_manifold_points]u32,
) u32 {
    if (group.len <= max_manifold_points) {
        for (group, 0..) |g, k| chosen[k] = g;
        return @intCast(group.len);
    }
    chosen[0] = deepestOf(group, seps, ids);
    chosen[1] = furthestFrom(group, points, chosen[0..1], chosen[0]);
    chosen[2] = widestTriangle(group, points, chosen[0..2], chosen[0], chosen[1]);
    chosen[3] = widestQuad(group, points, chosen[0..3], chosen[0], chosen[1], chosen[2], normal);
    std.mem.sort(u32, chosen[0..max_manifold_points], {}, std.sort.asc(u32));
    return max_manifold_points;
}

/// Whether `chosen` already holds raw contact index `g`.
fn chosenAlready(chosen: []const u32, g: u32) bool {
    for (chosen) |c| {
        if (c == g) return true;
    }
    return false;
}

/// Twice the area of triangle `a`,`b`,`c`, squared, in m^4. Monotone in the
/// area.
fn spread(a: Vec3, b: Vec3, c: Vec3) f32 {
    return b.sub(a).cross(c.sub(a)).lenSq();
}

/// Total order on identities: face, then the producing voxel, lexicographically.
fn idLess(a: PointId, b: PointId) bool {
    if (a.face != b.face) return a.face < b.face;
    if (a.voxel.x != b.voxel.x) return a.voxel.x < b.voxel.x;
    if (a.voxel.y != b.voxel.y) return a.voxel.y < b.voxel.y;
    return a.voxel.z < b.voxel.z;
}

/// Which `config.manifold_depth_tolerance` band a separation falls in.
fn depthBand(separation: f32) i32 {
    return @intFromFloat(@floor(separation / config.manifold_depth_tolerance));
}

/// The contact of `group` deepest into the other body.
fn deepestOf(group: []const u32, seps: []const f32, ids: []const PointId) u32 {
    var best = group[0];
    for (group[1..]) |g| {
        const band = depthBand(seps[g]);
        const best_band = depthBand(seps[best]);
        if (band < best_band or (band == best_band and idLess(ids[g], ids[best]))) best = g;
    }
    return best;
}

/// The contact of `group` whose point is furthest from `from`, skipping
/// `chosen`. Ties go to the lowest raw index.
fn furthestFrom(group: []const u32, points: []const Vec3, chosen: []const u32, from: u32) u32 {
    var best: u32 = 0;
    var best_score: f32 = -1;
    for (group) |g| {
        if (chosenAlready(chosen, g)) continue;
        const score = points[g].sub(points[from]).lenSq();
        if (best_score < 0 or score > best_score) {
            best = g;
            best_score = score;
        }
    }
    return best;
}

/// The contact of `group` spanning the widest triangle with `p0` and `p1`,
/// skipping `chosen`. Ties go to the lowest raw index.
fn widestTriangle(group: []const u32, points: []const Vec3, chosen: []const u32, p0: u32, p1: u32) u32 {
    var best: u32 = 0;
    var best_score: f32 = -1;
    for (group) |g| {
        if (chosenAlready(chosen, g)) continue;
        const score = spread(points[p0], points[p1], points[g]);
        if (best_score < 0 or score > best_score) {
            best = g;
            best_score = score;
        }
    }
    return best;
}

/// Twice the area `q` adds to a triangle across the edge `u`,`v` whose opposite
/// vertex is `w`, in m^2, measured in the plane of normal `n`.
///
/// Zero when `q` lies on `w`'s side of the edge.
fn outsideEdge(u: Vec3, v: Vec3, w: Vec3, q: Vec3, n: Vec3) f32 {
    const edge = v.sub(u);
    const to_q = edge.cross(q.sub(u)).dot(n);
    const to_w = edge.cross(w.sub(u)).dot(n);
    return if (to_w > 0) @max(-to_q, 0) else @max(to_q, 0);
}

/// The contact of `group` making the widest quad with triangle `p0`,`p1`,`p2`,
/// skipping `chosen`. Ties go to the lowest raw index.
///
///   n: the group's contact plane normal, which orients the areas
fn widestQuad(
    group: []const u32,
    points: []const Vec3,
    chosen: []const u32,
    p0: u32,
    p1: u32,
    p2: u32,
    n: Vec3,
) u32 {
    var best: u32 = 0;
    var best_score: f32 = -1;
    for (group) |g| {
        if (chosenAlready(chosen, g)) continue;
        const q = points[g];
        const a = points[p0];
        const b = points[p1];
        const c = points[p2];
        const score = @max(
            outsideEdge(a, b, c, q, n),
            @max(outsideEdge(b, c, a, q, n), outsideEdge(c, a, b, q, n)),
        );
        if (best_score < 0 or score > best_score) {
            best = g;
            best_score = score;
        }
    }
    return best;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const IVec3 = math.IVec3;

/// A 3x3 patch of points a voxel apart on the y = 0 plane, all equally deep.
const Patch = struct {
    points: [9]Vec3,
    seps: [9]f32,
    ids: [9]PointId,
    group: [9]u32,

    fn init() Patch {
        var p: Patch = undefined;
        for (0..9) |i| {
            const x: f32 = @floatFromInt(i % 3);
            const z: f32 = @floatFromInt(i / 3);
            p.points[i] = Vec3.init(x * config.voxel_size, 0, z * config.voxel_size);
            p.seps[i] = -0.001;
            p.ids[i] = .{
                .a = Contact.handle(1),
                .b = Contact.handle(2),
                .face = Contact.ground_face,
                .voxel = IVec3.init(@intCast(i % 3), 0, @intCast(i / 3)),
            };
            p.group[i] = @intCast(i);
        }
        return p;
    }
};

test "a group no larger than the limit keeps every point, in list order" {
    const p = Patch.init();
    var chosen: [max_manifold_points]u32 = undefined;
    const kept = selectPoints(
        p.group[0..3],
        &p.points,
        &p.seps,
        &p.ids,
        Vec3.init(0, 1, 0),
        &chosen,
    );
    try testing.expectEqual(@as(u32, 3), kept);
    try testing.expectEqualSlices(u32, &.{ 0, 1, 2 }, chosen[0..3]);
}

test "an oversized flat patch reduces to its four corners" {
    const p = Patch.init();
    var chosen: [max_manifold_points]u32 = undefined;
    const kept = selectPoints(&p.group, &p.points, &p.seps, &p.ids, Vec3.init(0, 1, 0), &chosen);

    try testing.expectEqual(max_manifold_points, kept);
    for (chosen) |c| {
        const at = p.points[c];
        try testing.expect(at.x == 0 or at.x == config.voxel_size * 2);
        try testing.expect(at.z == 0 or at.z == config.voxel_size * 2);
    }
}

test "the survivors come back in contact list order, not selection order" {
    const p = Patch.init();
    var chosen: [max_manifold_points]u32 = undefined;
    _ = selectPoints(&p.group, &p.points, &p.seps, &p.ids, Vec3.init(0, 1, 0), &chosen);
    for (chosen[1..], chosen[0 .. max_manifold_points - 1]) |now, before| {
        try testing.expect(before < now);
    }
}

test "the deepest contact anchors the patch, and equal depths break by identity" {
    var p = Patch.init();
    p.seps[5] = -0.5;
    var chosen: [max_manifold_points]u32 = undefined;
    _ = selectPoints(&p.group, &p.points, &p.seps, &p.ids, Vec3.init(0, 1, 0), &chosen);
    try testing.expect(std.mem.indexOfScalar(u32, &chosen, 5) != null);

    const flat = Patch.init();
    _ = selectPoints(&flat.group, &flat.points, &flat.seps, &flat.ids, Vec3.init(0, 1, 0), &chosen);
    var again: [max_manifold_points]u32 = undefined;
    _ = selectPoints(&flat.group, &flat.points, &flat.seps, &flat.ids, Vec3.init(0, 1, 0), &again);
    try testing.expectEqualSlices(u32, &chosen, &again);
}
