//! CPU spatial queries against a body registry: `raycast`, `raycastAll`,
//! `sweep`, `overlapAabb`, `overlapSphere`. `World` wraps all five.
//!
//! # Precision
//!
//! Every query takes a `Filter.precision`:
//!
//!   .body    reject on the body's world bounding box and stop there. One slab
//!            test per candidate, no grid descent, `query_dda_steps` zero.
//!   .voxel   descend into the body's voxel grid and report the voxel and its
//!            material. The default.
//!
//! # Filtering
//!
//! A body matches when `Body.layer & Filter.mask` is non-zero, its kind is in
//! `Filter.kinds`, and its handle is not `Filter.ignore`.
//!
//! # Traversal
//!
//! Body-level rejection reads `Body.voxelBounds`, never `Grid.bounds`, so
//! `grid_rows_scanned` stays at zero per query; see AGENTS.md invariant 3.
//! Voxel-level descent is the mip-skipping DDA `raymarch.comp` runs on the GPU,
//! over the same `Chunk.mip` pyramid, and must be kept in agreement with it;
//! see AGENTS.md invariant 19.
//!
//! # Broadphase
//!
//! `Candidates` is the body-candidate step every query goes through. It walks
//! the BVH over body boxes that `World` maintains -- see `physics/Bvh.zig` --
//! and every box it tests, node or body, is counted by `query_aabb_tests`.
//!
//! A tree box test rejects only bodies the finer test would also reject, so
//! every answer here is the one a scan over every body gives.
//!
//! Every entry point takes the tree beside the registry. It must describe the
//! bodies in their current pose; `World`'s wrappers rebuild it when it does not.
//!
//! # Ordering and determinism
//!
//! Candidates are visited in slot order whatever order the tree hands them
//! over, and a tie in distance goes to the lower slot. `raycastAll` reports hits
//! sorted by ascending distance, ties in slot order. Nothing here reads a clock,
//! a thread id or an allocator, so two runs over the same world return
//! byte-identical results.
//!
//! # Allocation
//!
//! None. Single-hit queries return an optional by value; multi-hit queries fill
//! a caller-provided slice and report what did not fit in `Results.dropped`,
//! which is also counted as `query_results_dropped`. A full slice is not an
//! error; see AGENTS.md invariant 4.
//!
//! # When a query is legal
//!
//! Never inside a `World.step` phase; `World`'s wrappers assert it. Legal from
//! the game's `input` hook, from the entity update hook, and anywhere else
//! between steps. See AGENTS.md invariant 18.
//!
//! # Units
//!
//! Metres, world space, right-handed with +Y up. A distance is measured along
//! the ray from its origin; a normal is a unit vector pointing out of the
//! surface that was hit.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("../core/config.zig");
const math = @import("../core/math.zig");
const material = @import("../voxel/material.zig");
const profile = @import("../core/profile.zig");
const Bvh = @import("Bvh.zig");
const Body = @import("../voxel/Body.zig");
const Chunk = @import("../voxel/Chunk.zig");
const Grid = @import("../voxel/Grid.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// Voxel steps one ray may take through one body. A ray that reaches it reports
/// no hit. Mirrors `MAX_STEPS` in `raymarch.comp`.
const max_steps: u32 = 4096;

/// Samples a voxel-precision sweep takes through one body's bounding box. Past
/// it the sweep reports the bounding-box time of impact, which is early, never
/// late.
const max_sweep_samples: u32 = 4096;

/// Fraction of a voxel a voxel-precision sweep advances between overlap tests.
const sweep_step: f32 = 0.5;

/// Broadphase candidates one query may collect. Every body can be a candidate,
/// so nothing is ever dropped for want of room.
const CandidateBuf = [config.budget.bodies]u32;

// -- inputs ------------------------------------------------------------------

/// A ray in world space.
pub const Ray = struct {
    /// Start point in world metres.
    origin: Vec3,
    /// Direction. Distances are reported in multiples of its length, so pass a
    /// unit vector to get metres.
    dir: Vec3,
    /// Longest distance considered, in metres.
    max_distance: f32 = std.math.floatMax(f32),
};

/// How deeply a query looks into a body.
pub const Precision = enum {
    /// The body's world bounding box, and no grid descent.
    body,
    /// The voxel grid, reporting the voxel coordinate and its material.
    voxel,
};

/// Body kinds a query considers.
pub const Kinds = packed struct {
    static: bool = false,
    dynamic: bool = false,
    kinematic: bool = false,
    sensor: bool = false,

    /// The three kinds that own solid geometry. The default.
    pub const solid: Kinds = .{ .static = true, .dynamic = true, .kinematic = true };
    /// Sensors alone.
    pub const sensors: Kinds = .{ .sensor = true };
    /// Every kind.
    pub const all: Kinds = .{ .static = true, .dynamic = true, .kinematic = true, .sensor = true };

    pub fn has(self: Kinds, kind: Body.Kind) bool {
        return switch (kind) {
            .static => self.static,
            .dynamic => self.dynamic,
            .kinematic => self.kinematic,
            .sensor => self.sensor,
        };
    }
};

/// Which bodies a query may hit, and how closely it looks at them.
pub const Filter = struct {
    /// Matched against `Body.layer`; a body is considered when the two share a
    /// bit. The default matches every layer.
    mask: u32 = ~@as(u32, 0),
    /// A body this query never hits, normally the one that issued it. `.none`
    /// ignores nothing.
    ignore: Body.Id = .none,
    /// Body kinds considered.
    kinds: Kinds = .solid,
    /// How deeply to look into a matching body.
    precision: Precision = .voxel,
};

// -- results -----------------------------------------------------------------

/// One thing a query found.
pub const Hit = struct {
    /// What was hit. A handle, so it may be held across a `World.step`.
    body: Body.Id,
    /// World-space contact point in metres.
    point: Vec3,
    /// Unit world-space normal, pointing out of the surface that was hit.
    normal: Vec3,
    /// Distance from the query's origin, in metres.
    distance: f32,
    /// Voxel coordinate in `body`'s lattice, or null from a `.body` precision
    /// query.
    voxel: ?IVec3 = null,
    /// Material at `voxel`, or `material.air` when `voxel` is null.
    material: u8 = material.air,
};

/// One body inside a volume.
pub const Overlap = struct {
    body: Body.Id,
    /// Solid voxels of `body` inside the volume, from a `.voxel` precision
    /// query. Zero from a `.body` precision query.
    voxels: u32 = 0,
};

/// What a multi-result query wrote, and what did not fit.
pub fn Results(comptime T: type) type {
    return struct {
        /// The prefix of the caller's slice that was written.
        items: []const T,
        /// Results the slice had no room for. Not an error; see AGENTS.md
        /// invariant 4.
        dropped: u32,
    };
}

// -- broadphase --------------------------------------------------------------

/// The body-candidate step every query goes through.
///
/// Collects the bodies the BVH offers for a region or a segment, then yields
/// each one that passes the filter and still has solid voxels, in ascending
/// slot order. The tree charges `query_aabb_tests` for every box it tested.
///
/// The buffer must be a `CandidateBuf`, so no candidate is ever dropped.
const Candidates = struct {
    bodies: *Body.Map,
    filter: Filter,
    slots: []const u32,
    at: usize = 0,

    const Entry = struct {
        id: Body.Id,
        body: *Body,
        box: Body.Aabb,
    };

    /// Bodies whose world box overlaps `region`.
    fn inRegion(bodies: *Body.Map, tree: *const Bvh, filter: Filter, region: Body.Aabb, buf: []u32) Candidates {
        const hits = tree.overlapBox(region, .query_aabb_tests, buf);
        return .{ .bodies = bodies, .filter = filter, .slots = hits.items };
    }

    /// Bodies whose world box, grown by `margin`, the segment crosses.
    fn alongRay(
        bodies: *Body.Map,
        tree: *const Bvh,
        filter: Filter,
        ray: Ray,
        margin: Vec3,
        buf: []u32,
    ) Candidates {
        const hits = tree.overlapRay(ray.origin, ray.dir, ray.max_distance, margin, .query_aabb_tests, buf);
        return .{ .bodies = bodies, .filter = filter, .slots = hits.items };
    }

    /// The next body worth testing, or null when the candidates run out.
    fn next(self: *Candidates) ?Entry {
        while (self.at < self.slots.len) {
            const slot = self.slots[self.at];
            self.at += 1;
            const body = self.bodies.atSlot(slot) orelse continue;
            if (!self.filter.kinds.has(body.kind)) continue;
            if (body.layer & self.filter.mask == 0) continue;
            const id = self.bodies.idAt(slot);
            if (id.eql(self.filter.ignore)) continue;
            const box = body.worldAabb() orelse continue;
            return .{ .id = id, .body = body, .box = box };
        }
        return null;
    }
};

// -- rays --------------------------------------------------------------------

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
fn castBody(id: Body.Id, body: *const Body, ray: Ray, limit: f32, precision: Precision) ?Hit {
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

    const span = slab(o, d, lo, hi) orelse return null;
    const enter = @max(span.t0, 0);
    const exit = @min(span.t1, limit / config.voxel_size);
    if (enter > exit) return null;

    if (precision == .body) {
        const normal = if (span.t0 > 0)
            body.rot.rotate(faceNormal(span.axis, stepOf(d)))
        else
            ray.dir.normalize().neg();
        return .{
            .body = id,
            .point = ray.origin.add(ray.dir.scale(enter * config.voxel_size)),
            .normal = normal,
            .distance = enter * config.voxel_size,
        };
    }
    return march(id, body, ray, o, d, enter, exit, if (span.t0 >= 0) span.axis else dominantAxis(d));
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
    const step = stepOf(d);
    const delta = Vec3.init(@abs(invOf(d.x)), @abs(invOf(d.y)), @abs(invOf(d.z)));
    var dda = seed(o, d, step, delta, enter, entry_axis);

    var steps: u32 = 0;
    while (steps < max_steps) : (steps += 1) {
        if (dda.t > exit) return null;
        profile.countFine(.query_dda_steps, 1);

        const coord = Chunk.chunkCoord(dda.cell);
        const local = Chunk.localCoord(dda.cell);
        const chunk = body.grid.chunkAt(coord);

        if (emptyRegionAt(chunk, coord, local)) |region| {
            switch (jumpPast(&dda, region, o, d, exit)) {
                .beyond => return null,
                .stalled => if (!advance(&dda)) return null,
                .reseeded => {},
            }
            continue;
        }

        if (chunk.?.isSolid(local)) {
            const normal = faceNormal(dda.axis, step);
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

        if (!advance(&dda)) return null;
    }
    return null;
}

// -- sweeps ------------------------------------------------------------------

/// A shape swept through the world.
pub const Shape = union(enum) {
    /// Half extents in metres, axis-aligned in world space and staying that way
    /// along the sweep.
    aabb: Vec3,
    /// Radius in metres.
    sphere: f32,
};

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
/// At `.body` precision the answer is exact against each body's world bounding
/// box. At `.voxel` precision it is refined in `sweep_step` voxel increments,
/// so it is never late and at worst half a voxel early. Against a rotated body
/// an `.aabb` shape is conservative and a `.sphere` shape stays exact; see
/// `latticeRange`.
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

    const half = halfExtents(shape);
    const ray: Ray = .{ .origin = origin, .dir = dir, .max_distance = max_distance };

    var buf: CandidateBuf = undefined;
    var best: ?Hit = null;
    var limit = max_distance;
    var it = Candidates.alongRay(bodies, tree, filter, ray, half, &buf);
    while (it.next()) |entry| {
        const grown = grow(entry.box, half);
        const span = slab(origin, dir, grown.min, grown.max) orelse continue;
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
        faceNormal(span.axis, stepOf(ray.dir))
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
        if (found(body, shapeAt(shape, center))) |v| {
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

// -- volumes -----------------------------------------------------------------

/// A world-space region a query tests bodies against.
const Volume = union(enum) {
    aabb: Body.Aabb,
    sphere: struct { center: Vec3, radius: f32 },

    /// The volume's own world bounding box, for the broadphase.
    fn bounds(self: Volume) Body.Aabb {
        return switch (self) {
            .aabb => |b| b,
            .sphere => |s| .{
                .min = s.center.sub(Vec3.splat(s.radius)),
                .max = s.center.add(Vec3.splat(s.radius)),
            },
        };
    }
};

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
/// Results are in slot order. Bodies past the end of `out` are dropped and
/// counted in `Results.dropped`, which is not an error.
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
    return overlapVolume(bodies, tree, .{ .sphere = .{ .center = center, .radius = radius } }, filter, out);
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
            found_voxels = countIn(entry.body, volume);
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

/// The shape `shape` occupies with its centre at `center`, as a `Volume`.
fn shapeAt(shape: Shape, center: Vec3) Volume {
    return switch (shape) {
        .aabb => |h| .{ .aabb = .{ .min = center.sub(h), .max = center.add(h) } },
        .sphere => |r| .{ .sphere = .{ .center = center, .radius = r } },
    };
}

/// Half extents of `shape`'s world bounding box, in metres.
fn halfExtents(shape: Shape) Vec3 {
    return switch (shape) {
        .aabb => |h| h,
        .sphere => |r| Vec3.splat(r),
    };
}

/// The lattice box of `body` that `volume` can reach, or null when it reaches
/// none of it.
///
/// Conservative for a rotated body: it is the lattice bounding box of the
/// volume's eight world corners, which contains the true intersection.
fn latticeRange(body: *const Body, volume: Volume) ?Grid.Bounds {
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
fn countIn(body: *const Body, volume: Volume) u32 {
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
fn found(body: *const Body, volume: Volume) ?IVec3 {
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
fn contains(body: *const Body, volume: Volume, v: IVec3) bool {
    return switch (volume) {
        .aabb => true,
        .sphere => |s| blk: {
            const reach = s.radius + config.voxel_size * 0.5;
            break :blk body.voxelCenterWorld(v).sub(s.center).lenSq() <= reach * reach;
        },
    };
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

    const range = latticeRange(a, shared) orelse return false;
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

// -- ray geometry ------------------------------------------------------------

/// The interval of a ray inside a box, and the axis it entered through.
const Span = struct {
    t0: f32,
    t1: f32,
    axis: u2,
};

/// `1/x`, or infinity when `x` is zero.
fn invOf(x: f32) f32 {
    return if (x != 0) 1.0 / x else std.math.inf(f32);
}

/// Per-axis sign of `d`, zero where the component is zero.
fn stepOf(d: Vec3) IVec3 {
    return IVec3.init(
        if (d.x > 0) 1 else if (d.x < 0) @as(i32, -1) else 0,
        if (d.y > 0) 1 else if (d.y < 0) @as(i32, -1) else 0,
        if (d.z > 0) 1 else if (d.z < 0) @as(i32, -1) else 0,
    );
}

/// Axis `d` points along most strongly.
fn dominantAxis(d: Vec3) u2 {
    const a = Vec3.init(@abs(d.x), @abs(d.y), @abs(d.z));
    if (a.x >= a.y and a.x >= a.z) return 0;
    return if (a.y >= a.z) 1 else 2;
}

/// Outward unit normal of the face crossed on `axis` while stepping `step`.
fn faceNormal(axis: u2, step: IVec3) Vec3 {
    return switch (axis) {
        0 => Vec3.init(if (step.x > 0) -1 else 1, 0, 0),
        1 => Vec3.init(0, if (step.y > 0) -1 else 1, 0),
        else => Vec3.init(0, 0, if (step.z > 0) -1 else 1),
    };
}

/// The interval of the ray `o + d * t` inside the box `[lo, hi]`, or null when
/// it misses. A zero direction component is decided by containment, so a ray
/// running along a face plane is handled.
fn slab(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) ?Span {
    var t0: f32 = -std.math.floatMax(f32);
    var t1: f32 = std.math.floatMax(f32);
    var axis: u2 = 0;

    inline for (.{ 0, 1, 2 }) |i| {
        const oi = component(o, i);
        const di = component(d, i);
        const loi = component(lo, i);
        const hii = component(hi, i);
        if (di == 0) {
            if (oi < loi or oi > hii) return null;
        } else {
            const inv = 1.0 / di;
            const a = (loi - oi) * inv;
            const b = (hii - oi) * inv;
            const near = @min(a, b);
            const far = @max(a, b);
            if (near > t0) {
                t0 = near;
                axis = i;
            }
            t1 = @min(t1, far);
        }
    }
    if (t1 < @max(t0, 0)) return null;
    return .{ .t0 = t0, .t1 = t1, .axis = axis };
}

/// The box grown by `half`, which may differ per axis.
fn grow(box: Body.Aabb, half: Vec3) Body.Aabb {
    return .{ .min = box.min.sub(half), .max = box.max.add(half) };
}

fn component(v: Vec3, comptime i: usize) f32 {
    return switch (i) {
        0 => v.x,
        1 => v.y,
        else => v.z,
    };
}

// -- lattice traversal -------------------------------------------------------

/// DDA traversal state, in one body's voxel lattice.
const Dda = struct {
    cell: IVec3,
    step: IVec3,
    t_max: Vec3,
    t_delta: Vec3,
    /// Distance along the ray, in lattice cells.
    t: f32,
    /// Axis last crossed, which is where the surface normal comes from.
    axis: u2,
};

/// Distance at which the ray leaves `cell` along one axis, from `t_enter`.
fn nextBoundary(p: f32, cell: i32, step: i32, delta: f32, t_enter: f32) f32 {
    if (step == 0) return std.math.inf(f32);
    const c: f32 = @floatFromInt(cell);
    const frac = if (step > 0) c + 1.0 - p else p - c;
    return t_enter + frac * delta;
}

/// Start a traversal at distance `t` along the ray.
fn seed(o: Vec3, d: Vec3, step: IVec3, delta: Vec3, t: f32, axis: u2) Dda {
    const p = o.add(d.scale(t));
    const cell = p.floorToI();
    return .{
        .cell = cell,
        .step = step,
        .t_delta = delta,
        .t = t,
        .axis = axis,
        .t_max = Vec3.init(
            nextBoundary(p.x, cell.x, step.x, delta.x, t),
            nextBoundary(p.y, cell.y, step.y, delta.y, t),
            nextBoundary(p.z, cell.z, step.z, delta.z, t),
        ),
    };
}

/// Move to the next cell along the nearest lattice plane.
///
/// False when the ray cannot advance, which happens only for a zero direction
/// component on the chosen axis.
fn advance(d: *Dda) bool {
    if (d.t_max.x < d.t_max.y and d.t_max.x < d.t_max.z) {
        if (d.step.x == 0) return false;
        d.cell.x += d.step.x;
        d.t = d.t_max.x;
        d.t_max.x += d.t_delta.x;
        d.axis = 0;
    } else if (d.t_max.y < d.t_max.z) {
        if (d.step.y == 0) return false;
        d.cell.y += d.step.y;
        d.t = d.t_max.y;
        d.t_max.y += d.t_delta.y;
        d.axis = 1;
    } else {
        if (d.step.z == 0) return false;
        d.cell.z += d.step.z;
        d.t = d.t_max.z;
        d.t_max.z += d.t_delta.z;
        d.axis = 2;
    }
    return true;
}

/// An axis-aligned region of the lattice known to hold no solid voxel.
const Region = struct {
    origin: Vec3,
    dim: f32,
};

/// The empty box containing `local`, or null when it may hold solid voxels.
///
/// An absent chunk is empty whole; a chunk that exists is empty over any mip
/// block its summary does not claim. Safe to skip, per AGENTS.md invariant 5.
fn emptyRegionAt(chunk: ?Chunk.Ptr, coord: IVec3, local: IVec3) ?Region {
    const c = chunk orelse return .{
        .origin = Chunk.chunkOrigin(coord).toVec3(),
        .dim = @floatFromInt(Chunk.dim),
    };
    if (c.mipOccupied(local)) return null;
    const block = IVec3.init(
        @divTrunc(local.x, Chunk.mip_block) * Chunk.mip_block,
        @divTrunc(local.y, Chunk.mip_block) * Chunk.mip_block,
        @divTrunc(local.z, Chunk.mip_block) * Chunk.mip_block,
    );
    return .{
        .origin = Chunk.chunkOrigin(coord).add(block).toVec3(),
        .dim = @floatFromInt(Chunk.mip_block),
    };
}

const Jump = enum {
    /// Landed past the empty region.
    reseeded,
    /// The jump makes no forward progress; step instead.
    stalled,
    /// The far side is past the ray's limit.
    beyond,
};

/// Re-seed the traversal just past `region`, skipping it whole.
///
/// Lands a nudge beyond the boundary plane, scaled with magnitude, so the next
/// iteration is always in a different cell. Mutates `dda` only on `.reseeded`.
fn jumpPast(dda: *Dda, region: Region, o: Vec3, d: Vec3, limit: f32) Jump {
    const exit = boxExit(o, d, region);
    if (!std.math.isFinite(exit.t) or !(exit.t > dda.t)) return .stalled;
    const next = exit.t + @max(1e-4, @abs(exit.t) * 1e-6);
    if (next > limit) return .beyond;
    dda.* = seed(o, d, dda.step, dda.t_delta, next, exit.axis);
    return .reseeded;
}

/// Where the ray leaves `region`, and through which axis.
fn boxExit(o: Vec3, d: Vec3, region: Region) struct { t: f32, axis: u2 } {
    var t: f32 = std.math.inf(f32);
    var axis: u2 = 0;
    inline for (.{ 0, 1, 2 }) |i| {
        const di = component(d, i);
        if (di != 0) {
            const oi = component(o, i);
            const plane = if (di > 0) component(region.origin, i) + region.dim else component(region.origin, i);
            const candidate = (plane - oi) / di;
            if (candidate < t) {
                t = candidate;
                axis = i;
            }
        }
    }
    return .{ .t = t, .axis = axis };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const edit = @import("../voxel/edit.zig");

/// A world of bodies drawing from one pool, built without a `World`.
const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    tree: Bvh = .{},

    fn deinit(self: *Fixture) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(testing.allocator);
        self.bodies.deinit(testing.allocator);
        self.tree.deinit(testing.allocator);
        self.pool.deinit(testing.allocator);
    }

    /// Rebuild the broadphase tree. Every query needs one describing the
    /// bodies as they are now, so call this after moving or turning one.
    fn index(self: *Fixture) void {
        self.tree.reserve(testing.allocator) catch unreachable;
        self.tree.clear();
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            const box = e.ptr.worldAabb() orelse continue;
            self.tree.add(box, e.id.index);
        }
        _ = self.tree.build();
    }

    /// A refreshed body of `kind` filling the lattice box `[lo, hi]`, with its
    /// centre of mass at `at`.
    fn addBox(self: *Fixture, kind: Body.Kind, lo: IVec3, hi: IVec3, at: Vec3) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try edit.fillBox(testing.allocator, &body, lo, hi, material.concrete);
        try body.refresh(testing.allocator);
        body.pos = at;
        const id = try self.bodies.add(testing.allocator, body);
        self.index();
        return id;
    }
};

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

test "a query never scans a grid's rows" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), Vec3.zero);
    _ = try f.addBox(.dynamic, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.init(4, 0, 0));

    profile.beginRun(0);
    defer profile.endRun(0);

    var hits: [8]Hit = undefined;
    _ = raycast(&f.bodies, &f.tree, alongX(0, 0), .{});
    _ = raycastAll(&f.bodies, &f.tree, alongX(0, 0), .{}, &hits);
    _ = sweep(&f.bodies, &f.tree, .{ .sphere = 0.2 }, Vec3.init(-10, 0, 0), Vec3.init(1, 0, 0), 100, .{});

    var found_bodies: [8]Overlap = undefined;
    _ = overlapSphere(&f.bodies, &f.tree, Vec3.zero, 1.0, .{}, &found_bodies);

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

test "a sweep stops before it touches and the sphere fits through a gap" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(1, 9, 9), Vec3.zero);

    const origin = Vec3.init(-10, 0, 0);
    const dir = Vec3.init(1, 0, 0);
    const radius: f32 = 0.25;
    const hit = sweep(&f.bodies, &f.tree, .{ .sphere = radius }, origin, dir, 100, .{}).?;

    const contact = raycast(&f.bodies, &f.tree, .{ .origin = origin, .dir = dir }, .{}).?;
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

/// A grid of small dynamic bodies plus one large static floor, enough that the
/// tree has real interior nodes.
fn addCluster(f: *Fixture) !void {
    _ = try f.addBox(.static, IVec3.init(-8, -3, -8), IVec3.init(24, -2, 24), Vec3.zero);
    var i: i32 = 0;
    while (i < 24) : (i += 1) {
        const at = Vec3.init(
            @as(f32, @floatFromInt(@mod(i, 5))) * 0.7,
            @as(f32, @floatFromInt(@divFloor(i, 5))) * 0.6,
            @as(f32, @floatFromInt(@mod(i, 3))) * 0.9,
        );
        _ = try f.addBox(.dynamic, IVec3.zero, IVec3.init(3, 3, 3), at);
    }
}

/// A tree holding the body in `slot` alone, so a query over it looks at that
/// body and no other.
fn soloTree(f: *Fixture, slot: usize, out: *Bvh) void {
    out.reserve(testing.allocator) catch unreachable;
    out.clear();
    const body = f.bodies.atSlot(slot).?;
    if (body.worldAabb()) |box| out.add(box, f.bodies.idAt(slot).index);
    _ = out.build();
}

test "the tree broadphase returns what a scan over every body returns" {
    var f: Fixture = .{};
    defer f.deinit();
    try addCluster(&f);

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
            soloTree(&f, slot, &solo);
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

test "an overlap over the tree lists the same bodies a scan would, in slot order" {
    var f: Fixture = .{};
    defer f.deinit();
    try addCluster(&f);

    const box: Body.Aabb = .{ .min = Vec3.init(-0.4, -0.4, -0.4), .max = Vec3.init(1.6, 1.2, 1.4) };
    var expected: [64]Body.Id = undefined;
    var n: usize = 0;
    for (0..f.bodies.slotCount()) |slot| {
        const body = f.bodies.atSlot(slot) orelse continue;
        const world = body.worldAabb() orelse continue;
        if (!box.overlaps(world)) continue;
        if (countIn(body, .{ .aabb = box }) == 0) continue;
        expected[n] = f.bodies.idAt(slot);
        n += 1;
    }
    try testing.expect(n > 2);

    var out: [64]Overlap = undefined;
    const found_bodies = overlapAabb(&f.bodies, &f.tree, box, .{}, &out);
    try testing.expectEqual(n, found_bodies.items.len);
    for (found_bodies.items, expected[0..n]) |got, want| try testing.expect(got.body.eql(want));
}

test "a sweep over the tree agrees with a sweep over every body" {
    var f: Fixture = .{};
    defer f.deinit();
    try addCluster(&f);

    var solo: Bvh = .{};
    defer solo.deinit(testing.allocator);

    const origin = Vec3.init(-6, 0.05, 0.05);
    const dir = Vec3.init(1, 0, 0);
    const shape: Shape = .{ .sphere = 0.15 };

    var wanted: ?Hit = null;
    for (0..f.bodies.slotCount()) |slot| {
        soloTree(&f, slot, &solo);
        const one = sweep(&f.bodies, &solo, shape, origin, dir, 60, .{}) orelse continue;
        if (wanted == null or one.distance < wanted.?.distance) wanted = one;
    }

    const got = sweep(&f.bodies, &f.tree, shape, origin, dir, 60, .{});
    try testing.expectEqual(wanted == null, got == null);
    try testing.expect(wanted != null);
    try testing.expect(wanted.?.body.eql(got.?.body));
    try testing.expectEqual(wanted.?.distance, got.?.distance);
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

test "the volume scan agrees with the voxel count" {
    var f: Fixture = .{};
    defer f.deinit();
    _ = try f.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(3, 3, 3), Vec3.zero);
    const body = f.bodies.atSlot(0).?;

    const near: Volume = .{ .sphere = .{ .center = Vec3.zero, .radius = 0.05 } };
    const far: Volume = .{ .sphere = .{ .center = Vec3.init(0, 100, 0), .radius = 1 } };
    try testing.expect(found(body, near) != null);
    try testing.expect(found(body, far) == null);
    try testing.expectEqual(@as(u32, 0), countIn(body, far));
}
