//! Contact generation between voxel bodies.
//!
//! Produces the contact list `physics/solver.zig` consumes. Collision is voxel
//! against voxel: there is no convex hull, no GJK and no shape conversion, so a
//! body created this frame can collide immediately.
//!
//! # Model
//!
//! Each surface voxel of a moving body is treated as an oriented box one voxel
//! across, tested against the other body's occupancy grid. Its centre is probed
//! for the nearest *exposed* face of the voxel it landed in, so a voxel resting
//! on a wall is pushed out along the surface normal rather than sideways through
//! the wall, and `voxelExtent` gives how far the box reaches towards that face.
//!
//! The normal is always one of the *other* body's face normals, so a contact
//! resolves along the surface being rested on. See `docs/physics.md`.
//!
//! Contacts are generated up to `speculative_margin` before touching, and the
//! solver handles the not-yet-touching case. This keeps the contact set stable
//! between frames, which is what lets warm starting work and bodies sleep.
//!
//! # Pairs
//!
//! Only dynamic, awake bodies act as the first body. Every other body but a
//! `.sensor` is tested against them, so dynamic-dynamic pairs are generated in
//! both directions and produce two sets of contact points.
//!
//! Broadphase asks the BVH over body boxes for the bodies overlapping the first
//! body's own box -- see `physics/Bvh.zig` -- so pair finding is O(awake bodies
//! * log bodies). The tree must describe the bodies in their current pose;
//! `World` rebuilds it immediately before this phase. Candidates arrive in slot
//! order, so the contact list is the one an all-pairs scan would produce, in the
//! same order. Boxes tested are counted in `broadphase_aabb_tests` and surviving
//! pairs in `broadphase_candidates`.
//!
//! A `.sensor` body appears on neither side: it never reaches the solver, never
//! joins an island and never carries an impulse. `World`'s sensor phase is what
//! reports what overlaps it.
//!
//! `generateParallel` splits the first bodies across threads and concatenates
//! the parts in slot order, so it returns the list `generate` returns.
//!
//! # Reduction
//!
//! Two flat voxel faces resting on each other produce hundreds of contacts that
//! share one plane and say one thing. `reduce` coalesces them: per body pair,
//! per contact plane, at most `max_manifold_points` points reach the solver.
//! Each keeps the `PointId` it was generated with, which is what lets the
//! warm-start cache match it across frames. `reduce` runs between generation
//! and the solve, and its `Manifolds.points` is what `World` hands
//! `islands.build` and `physics/solver.zig`.
//!
//! # Units and conventions
//!
//! Metres and seconds. A contact normal points out of body `b` and into body
//! `a`. Negative separation means penetrating. The ground plane at y = 0 is not
//! a body; contacts against it use `ground` as the second body.
//!
//! # Materials
//!
//! A contact touches one material on each side, and carries the combined
//! coefficients rather than the two indices: friction is the geometric mean and
//! restitution the larger of the two, both resolved once here by
//! `voxel/material.zig` so the solver's per-substep loop only reads a float.
//! The ground plane has no material, so a ground contact carries the body's own
//! coefficients unchanged.
//!
//! Thread safety: `generate` is single-threaded. `generateParallel` reads the
//! bodies from several threads, and each task writes only its own part.
//! `reduce` is single-threaded, and runs on the merged list so that its output
//! does not depend on how generation fanned out.
const std = @import("std");
const config = @import("../core/config.zig");
const math = @import("../core/math.zig");
const profile = @import("../core/profile.zig");
const Body = @import("../voxel/Body.zig");
const Bvh = @import("Bvh.zig");
const material = @import("../voxel/material.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// Sentinel second body meaning the infinite ground plane at y = 0.
///
/// The plane has infinite mass and no transform, so the solver treats a contact
/// against it as one-sided.
pub const ground = Body.Id.none;

/// Index into `Body.neighbours` of the ground plane's only face, +Y.
const ground_face: usize = 3;

/// Geometric identity of one contact point, stable from one frame to the next.
///
/// Derived from the pair of bodies, the face of the *reference* body the
/// contact rests on, and the voxel cell of the reference lattice the contact
/// point falls in. The reference body is `b`, or the world lattice when `b` is
/// `ground`.
///
/// Nothing in it comes from a position in a list, so a point keeps its identity
/// when the contact list is reordered, when a body wakes, and when a voxel
/// elsewhere on either surface is destroyed. A contact point is a surface voxel
/// centre, so it sits mid-cell while the two lattices are aligned and the pair
/// may slide up to half a voxel before the cell changes.
///
/// Two points of one manifold whose points fall in the same cell share an
/// identity. `Cache.capture` keeps the first of them and both warm start from
/// that one impulse.
pub const PointId = struct {
    a: Body.Id,
    b: Body.Id,
    /// Index into `Body.neighbours` of the reference body's face this contact
    /// rests on. 3, the +Y face, for a ground contact.
    face: u8,
    /// Voxel coordinate of the reference lattice holding the contact point.
    cell: IVec3,
};

/// The identity of a contact at world point `point` against face `face` of `b`.
///
///   other: the body `b` resolves to, or null for the ground plane
fn pointId(a: Body.Id, b: Body.Id, other: ?*const Body, face: usize, point: Vec3) PointId {
    return .{
        .a = a,
        .b = b,
        .face = @intCast(face),
        .cell = if (other) |o|
            o.worldToVoxel(point)
        else
            point.scale(1.0 / config.voxel_size).floorToI(),
    };
}

pub const Contact = struct {
    a: Body.Id,
    b: Body.Id,
    /// Identity of this contact point, from geometry alone. `reduce` warm
    /// starts a point it keeps from the previous frame's impulse under this
    /// key.
    id: PointId,
    /// World-space centre of the surface voxel of `a` that produced this
    /// contact. The bodies touch `voxelExtent` from it along `-normal`, which
    /// is where the solver applies the impulse.
    point: Vec3,
    /// World-space normal, pointing out of `b` and into `a`.
    normal: Vec3,
    /// Anchors from each body's centre of mass to the contact point, stored in
    /// that body's *local* frame. The solver rotates them into world space
    /// every substep and re-derives the separation from them, which is the
    /// whole point of substepping: the constraint tracks the body as it moves
    /// instead of being frozen at the start of the frame.
    /// For ground contacts `anchor_b` is already a world point.
    anchor_a: Vec3,
    anchor_b: Vec3,
    /// Separation at generation time, in metres. Negative means penetrating.
    separation: f32,
    /// Coulomb friction coefficient for this contact's material pair.
    friction: f32,
    /// Coefficient of restitution for this contact's material pair.
    restitution: f32,
    /// Relative normal velocity at generation time, in m/s. Negative means the
    /// bodies are approaching. Sampled before this frame's gravity is
    /// integrated, which is the speed the restitution pass rebounds from.
    approach_velocity: f32,
    /// Accumulated impulses, kept across substeps within a frame.
    normal_impulse: f32 = 0,
    tangent_impulse: [2]f32 = .{ 0, 0 },
    /// Accumulated angular impulses in kg m^2/s, about the normal and then the
    /// two tangent axes. Not warm started: the cache carries the linear axes
    /// only.
    angular_impulse: [3]f32 = .{ 0, 0, 0 },
};

/// The frame's contacts, stored struct-of-arrays.
///
/// The solver walks the whole set once per substep touching a few fields at a
/// time, so a struct-of-arrays layout keeps each pass sequential in memory.
pub const List = std.MultiArrayList(Contact);

pub const Stats = struct {
    generated: u32 = 0,
    /// Contacts that did not fit in the budget. Not an error: a design decision
    /// surfaced as a number, so silent truncation cannot masquerade as success.
    dropped: u32 = 0,
    pairs_tested: u32 = 0,
};

const half = config.voxel_size * 0.5;

/// How far one of `body`'s voxels reaches from its centre along world direction
/// `dir`, in metres.
///
///   dir: unit vector in world space
///
/// The support function of a voxel-sized box under the body's rotation: half a
/// voxel along any of the body's own axes, `sqrt(3)` times that along a body
/// diagonal. Depends only on the rotation, so one value covers every voxel of
/// one body.
pub fn voxelExtent(body: *const Body, dir: Vec3) f32 {
    const local = body.dirToLocal(dir);
    return half * (@abs(local.x) + @abs(local.y) + @abs(local.z));
}

/// `voxelExtent` of one of `a`'s voxels along each of `b`'s three axes, in
/// metres.
///
/// Indexed by a `Body.neighbours` face divided by two, which covers every
/// normal `probe` can return: a box reaches equally far along an axis and its
/// negation.
fn axisExtents(a: *const Body, b: *const Body) [3]f32 {
    return .{
        voxelExtent(a, b.rot.rotate(Vec3.init(1, 0, 0))),
        voxelExtent(a, b.rot.rotate(Vec3.init(0, 1, 0))),
        voxelExtent(a, b.rot.rotate(Vec3.init(0, 0, 1))),
    };
}

/// How far before touching a contact is generated, in metres.
///
/// A contact within this distance is created with positive separation; the
/// solver only resists motion that would close the remaining gap. Larger values
/// make the contact set more stable and slightly more expensive.
pub const speculative_margin = config.voxel_size * 0.5;

/// Impulses carried from one frame to the next, keyed by `PointId`.
///
/// `reduce` seeds each manifold point it keeps from the matching entry, so a
/// resting contact starts each frame already carrying its load instead of
/// rediscovering it. Raw contacts are never warm started: only a point that
/// survives reduction reaches the solver, and only such a point is captured.
///
/// A manifold whose supporting voxels are gone is not generated at all, so its
/// entry is not rewritten and disappears with the next `capture`. A fragment
/// that collapse split off carries a new `Body.Id`, so every one of its points
/// has a new identity and it starts cold.
///
/// Usage: `reduce` reads it; `capture` rewrites it after the solve. Both take
/// an allocator.
pub const Cache = struct {
    const Key = struct {
        a: u32,
        b: u32,
        face: u8,
        cx: i32,
        cy: i32,
        cz: i32,
    };
    const Impulses = struct {
        normal: f32,
        tangent: [2]f32,
    };

    prev: std.AutoHashMapUnmanaged(Key, Impulses) = .empty,

    pub fn deinit(self: *Cache, gpa: std.mem.Allocator) void {
        self.prev.deinit(gpa);
        self.* = undefined;
    }

    fn key(id: PointId) Key {
        return .{
            .a = @bitCast(id.a),
            .b = @bitCast(id.b),
            .face = id.face,
            .cx = id.cell.x,
            .cy = id.cell.y,
            .cz = id.cell.z,
        };
    }

    fn lookup(self: *const Cache, id: PointId) ?Impulses {
        return self.prev.get(key(id));
    }

    /// Record this frame's solved impulses for the next frame to warm start
    /// from. Points that no longer exist simply fall out of the map, and the
    /// first of two points sharing an identity is the one kept.
    pub fn capture(self: *Cache, gpa: std.mem.Allocator, list: *const List) !void {
        self.prev.clearRetainingCapacity();
        const slice = list.slice();
        const ids = slice.items(.id);
        const normals = slice.items(.normal_impulse);
        const tangents = slice.items(.tangent_impulse);
        for (0..list.len) |i| {
            if (normals[i] == 0 and tangents[i][0] == 0 and tangents[i][1] == 0) continue;
            const gop = try self.prev.getOrPut(gpa, key(ids[i]));
            if (gop.found_existing) continue;
            gop.value_ptr.* = .{ .normal = normals[i], .tangent = tangents[i] };
        }
    }
};

/// Signed distance from a world point to a body's voxel surface.
///
///   other: body to test against
///   point: world-space point, normally a surface voxel centre
///
/// Returns the index into `Body.neighbours` of the face it measured against,
/// the world-space push direction, the signed distance in metres -- negative
/// when the point is inside the surface, positive when it is within a voxel of
/// it -- and the material index of the solid voxel measured against. Null when
/// the point is neither inside nor adjacent to a solid voxel, and also when it
/// is inside a voxel with no exposed face, since there is no direction to push
/// such a point.
///
/// The distance is to the point, not to the box around it: a caller holding a
/// voxel subtracts its `voxelExtent` along the normal to get the separation.
///
/// Only faces exposed to air are considered, so a point inside a wall is pushed
/// out the way it came rather than deeper in.
fn probe(other: *const Body, point: Vec3) ?struct { face: usize, normal: Vec3, distance: f32, material: u8 } {
    const local = other.worldToLocal(point).scale(1.0 / config.voxel_size);
    const v = local.floorToI();
    const frac = Vec3.init(
        local.x - @as(f32, @floatFromInt(v.x)),
        local.y - @as(f32, @floatFromInt(v.y)),
        local.z - @as(f32, @floatFromInt(v.z)),
    );
    const to_face_by_neighbour = [6]f32{ frac.x, 1 - frac.x, frac.y, 1 - frac.y, frac.z, 1 - frac.z };

    if (other.grid.isSolid(v)) {
        var best: f32 = std.math.floatMax(f32);
        var best_i: ?usize = null;
        for (Body.neighbours, 0..) |n, i| {
            if (other.grid.isSolid(v.add(n))) continue;
            if (to_face_by_neighbour[i] < best) {
                best = to_face_by_neighbour[i];
                best_i = i;
            }
        }
        const i = best_i orelse return null;
        return .{
            .face = i,
            .normal = other.rot.rotate(Body.neighbours[i].toVec3()),
            .distance = -best * config.voxel_size,
            .material = other.grid.at(v),
        };
    }

    var best: f32 = std.math.floatMax(f32);
    var best_i: ?usize = null;
    for (Body.neighbours, 0..) |n, i| {
        if (!other.grid.isSolid(v.add(n))) continue;
        if (to_face_by_neighbour[i] < best) {
            best = to_face_by_neighbour[i];
            best_i = i;
        }
    }
    const i = best_i orelse return null;
    return .{
        .face = i,
        .normal = other.rot.rotate(Body.neighbours[i].toVec3().neg()),
        .distance = best * config.voxel_size,
        .material = other.grid.at(v.add(Body.neighbours[i])),
    };
}

/// Build the frame's contact list.
///
///   bodies: every body in the world; surface lists and bounds must be current
///   out:    cleared and refilled; capacity is retained
///   gpa:    grows `out` if its capacity was not preallocated
///
/// Every contact comes out cold: `reduce` is what warm starts the points that
/// reach the solver.
///
/// Returns counts including how many contacts were dropped for exceeding
/// `config.budget.contacts`, which is a budget decision rather than an error.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
///
/// Complexity: O(awake bodies * log bodies) pair tests, plus O(surface voxels)
/// per overlapping pair.
pub fn generate(
    bodies: *Body.Map,
    tree: *const Bvh,
    out: *List,
    gpa: std.mem.Allocator,
) !Stats {
    const zone = profile.begin(.narrowphase);
    defer zone.end();

    out.clearRetainingCapacity();
    var stats: Stats = .{};
    try generateSlots(bodies, tree, out, gpa, config.budget.contacts, 0, bodies.slotCount(), &stats);
    return stats;
}

/// Append the contacts of every first body in slot range `[from, to)`.
///
///   limit: contacts `out` may hold before the rest are counted as dropped
///
/// Reads every body and writes only `out` and `stats`, so two calls over
/// disjoint ranges, writing to different lists, may run at the same time.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
fn generateSlots(
    bodies: *Body.Map,
    tree: *const Bvh,
    out: *List,
    gpa: std.mem.Allocator,
    limit: usize,
    from: usize,
    to: usize,
    stats: *Stats,
) !void {
    var candidates: CandidateBuf = undefined;
    for (from..to) |slot| {
        const a = bodies.atSlot(slot) orelse continue;
        if (a.kind != .dynamic or a.asleep) continue;
        const a_box = a.worldAabb() orelse continue;
        const a_id = bodies.idAt(slot);

        try groundContacts(out, gpa, stats, limit, a_id, a);

        const near = tree.overlapBox(a_box, .broadphase_aabb_tests, &candidates);
        for (near.items) |other_slot| {
            const other_id = bodies.idAt(other_slot);
            if (other_id.eql(a_id)) continue;
            const b = bodies.atSlot(other_slot) orelse continue;
            if (b.kind == .sensor) continue;
            if (b.kind == .dynamic and b.asleep and a.asleep) continue;
            const b_box = b.worldAabb() orelse continue;
            stats.pairs_tested += 1;
            profile.count(.broadphase_candidates, 1);

            const extents = axisExtents(a, b);
            const reach = @max(extents[0], @max(extents[1], extents[2])) + speculative_margin;

            for (a.surface.items) |v| {
                const p = a.voxelCenterWorld(v);
                if (p.x < b_box.min.x - reach or p.x > b_box.max.x + reach) continue;
                if (p.y < b_box.min.y - reach or p.y > b_box.max.y + reach) continue;
                if (p.z < b_box.min.z - reach or p.z > b_box.max.z + reach) continue;

                const hit = probe(b, p) orelse continue;
                const separation = hit.distance - extents[hit.face >> 1];
                if (separation >= speculative_margin) continue;
                const pair = a.grid.at(v);
                try push(out, gpa, stats, limit, .{
                    .a = a_id,
                    .b = other_id,
                    .id = pointId(a_id, other_id, b, hit.face, p),
                    .point = p,
                    .normal = hit.normal,
                    .anchor_a = a.rot.rotateInv(p.sub(a.pos)),
                    .anchor_b = b.rot.rotateInv(p.sub(b.pos)),
                    .separation = separation,
                    .friction = material.contact.friction(pair, hit.material),
                    .restitution = material.contact.restitution(pair, hit.material),
                    .approach_velocity = a.velocityAt(p).sub(b.velocityAt(p)).dot(hit.normal),
                });
            }
        }
    }
}

/// One part's worth of generation, plus the profiler's thread-local merge.
///
/// The part's capacity is its contact limit, so it fills and counts the rest as
/// `dropped` instead of growing, and the allocator is never reached.
fn partTask(
    bodies: *Body.Map,
    tree: *const Bvh,
    part: *List,
    gpa: std.mem.Allocator,
    from: usize,
    to: usize,
    stats: *Stats,
) void {
    generateSlots(bodies, tree, part, gpa, part.capacity, from, to, stats) catch {};
    profile.flushThread();
}

/// Surface voxels a task must be given before it is worth starting.
const min_surface_per_task: usize = 128;

/// Broadphase candidates one first body may collect. Every body can be a
/// candidate, so nothing is ever dropped for want of room.
const CandidateBuf = [config.budget.bodies]u32;

/// Split of the first bodies across tasks, by slot.
const Split = struct {
    /// Slot range of task `i` is `[bounds[i], bounds[i + 1])`.
    bounds: [config.max_workers + 1]usize,
    /// Tasks worth starting, at least 1.
    tasks: usize,
};

/// Divide the slots into at most `max_tasks` ranges of roughly equal
/// surface-voxel count, the narrowphase's unit of cost.
///
/// The task count is also capped by the number of first bodies, since a range
/// cannot hold less than one, and by `min_surface_per_task`.
fn splitSlots(bodies: *Body.Map, max_tasks: usize) Split {
    const slots = bodies.slotCount();

    var total: usize = 0;
    var first_bodies: usize = 0;
    for (0..slots) |slot| {
        const a = bodies.atSlot(slot) orelse continue;
        if (a.kind != .dynamic or a.asleep) continue;
        total += a.surface.items.len;
        first_bodies += 1;
    }

    const tasks = @max(1, @min(@min(max_tasks, first_bodies), total / min_surface_per_task));
    var split: Split = .{ .bounds = @splat(slots), .tasks = tasks };
    split.bounds[0] = 0;

    var running: usize = 0;
    var next: usize = 1;
    for (0..slots) |slot| {
        if (next >= tasks) break;
        const a = bodies.atSlot(slot) orelse continue;
        if (a.kind != .dynamic or a.asleep) continue;
        running += a.surface.items.len;
        while (next < tasks and running * tasks >= total * next) : (next += 1) {
            split.bounds[next] = slot + 1;
        }
    }
    while (next <= tasks) : (next += 1) split.bounds[next] = slots;
    return split;
}

/// `generate`, with the first bodies spread over `parts.len` tasks.
///
///   parts: per-task scratch lists, each cleared here; their capacities are the
///          per-task share of `config.budget.contacts`
///   io:    task runner; the calling thread fills `parts[0]` itself
///
/// Returns the contact list `generate` returns, in the same order.
///
/// Uses fewer parts than it was given, and runs on the calling thread alone,
/// when the frame's surface voxels do not amount to `min_surface_per_task`
/// each.
///
/// The contact budget is per part rather than global, so a frame that overruns
/// it drops a different set of contacts than `generate` drops. `dropped` counts
/// them either way.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
pub fn generateParallel(
    bodies: *Body.Map,
    tree: *const Bvh,
    out: *List,
    gpa: std.mem.Allocator,
    io: std.Io,
    parts: []List,
) !Stats {
    const zone = profile.begin(.narrowphase);
    defer zone.end();

    out.clearRetainingCapacity();
    var stats: Stats = .{};
    const split = splitSlots(bodies, parts.len);
    if (split.tasks <= 1) {
        try generateSlots(bodies, tree, out, gpa, config.budget.contacts, 0, bodies.slotCount(), &stats);
        return stats;
    }

    for (parts[0..split.tasks]) |*part| part.clearRetainingCapacity();
    var shares: [config.max_workers]Stats = @splat(.{});

    var group: std.Io.Group = .init;
    for (1..split.tasks) |i| {
        group.async(io, partTask, .{
            bodies,          tree,                &parts[i],  gpa,
            split.bounds[i], split.bounds[i + 1], &shares[i],
        });
    }
    partTask(bodies, tree, &parts[0], gpa, split.bounds[0], split.bounds[1], &shares[0]);
    group.await(io) catch {};

    for (parts[0..split.tasks], shares[0..split.tasks]) |*part, share| {
        stats.pairs_tested += share.pairs_tested;
        stats.dropped += share.dropped;
        try appendPart(out, gpa, &stats, part);
    }
    return stats;
}

/// Move one part's contacts onto the end of `out`, dropping any past the
/// global budget.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
fn appendPart(out: *List, gpa: std.mem.Allocator, stats: *Stats, part: *const List) !void {
    const room = config.budget.contacts -| out.len;
    const take = @min(room, part.len);
    stats.dropped += @intCast(part.len - take);
    try out.ensureUnusedCapacity(gpa, take);
    for (0..take) |i| out.appendAssumeCapacity(part.get(i));
    stats.generated += @intCast(take);
}

/// Append `a`'s contacts against the ground plane at y = 0.
///
/// The plane has no material, so each contact carries the coefficients of the
/// surface voxel of `a` that produced it, uncombined. Against a fixed normal the
/// extent depends only on `a`'s rotation, so it is found once here.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
fn groundContacts(
    out: *List,
    gpa: std.mem.Allocator,
    stats: *Stats,
    limit: usize,
    id: Body.Id,
    a: *const Body,
) !void {
    const extent = voxelExtent(a, Vec3.init(0, 1, 0));
    for (a.surface.items) |v| {
        const p = a.voxelCenterWorld(v);
        const separation = p.y - extent;
        if (separation >= speculative_margin) continue;
        const mat = a.grid.at(v);
        try push(out, gpa, stats, limit, .{
            .a = id,
            .b = ground,
            .id = pointId(id, ground, null, ground_face, p),
            .point = p,
            .normal = Vec3.init(0, 1, 0),
            .anchor_a = a.rot.rotateInv(p.sub(a.pos)),
            .anchor_b = p,
            .separation = separation,
            .friction = material.get(mat).contact.friction,
            .restitution = material.get(mat).contact.restitution,
            .approach_velocity = a.velocityAt(p).y,
        });
    }
}

fn push(out: *List, gpa: std.mem.Allocator, stats: *Stats, limit: usize, c: Contact) !void {
    if (out.len >= limit) {
        stats.dropped += 1;
        return;
    }
    try out.append(gpa, c);
    stats.generated += 1;
}

// -- reduction ---------------------------------------------------------------

/// Points one contact plane may contribute to the solve.
pub const max_manifold_points: u32 = 4;

/// Contact planes one body pair may hold before its remaining contacts pass
/// through unreduced.
const max_planes_per_pair: usize = 32;

/// Marker in `Manifolds.plane_of` for a contact that matched no plane group.
const no_plane: u8 = 255;

/// One shared contact plane between one body pair, and the points kept on it.
pub const Manifold = struct {
    a: Body.Id,
    b: Body.Id,
    /// World normal shared by the group, out of `b` and into `a`.
    normal: Vec3,
    /// Offset of the plane along `normal`, in metres.
    offset: f32,
    /// Index of the group's first point in `Manifolds.points`.
    first: u32,
    /// Points kept, at most `max_manifold_points`.
    count: u32,
    /// Contacts the group held before selection.
    candidates: u32,
};

/// What one `reduce` did.
pub const Reduction = struct {
    manifolds: u32 = 0,
    /// Points handed to the solver, the length of `Manifolds.points`.
    points: u32 = 0,
    /// Of those, points of a group small enough to keep whole. A fractured or
    /// curved surface groups into many such small planes rather than one bad
    /// one, so this is the share of the solve that reduction could not help.
    unreduced: u32 = 0,
    /// Points seeded from the previous frame's impulses.
    warm_started: u32 = 0,
    /// Plane groups discarded, for exceeding `config.budget.manifolds` or for
    /// having had every one of their points dropped.
    manifolds_dropped: u32 = 0,
    /// Points discarded for exceeding `config.budget.manifold_points`.
    points_dropped: u32 = 0,
};

/// One contact plane while a pair is being grouped.
const Plane = struct {
    normal: Vec3,
    offset: f32,
};

/// The frame's manifolds, the points they kept, and reduction's scratch.
///
/// `points` is the contact list the solver is given. `reserve` sizes every
/// buffer from `config.budget`, so `reduce` neither allocates nor fails.
pub const Manifolds = struct {
    items: std.ArrayList(Manifold) = .empty,
    points: List = .empty,
    /// Plane group of each raw contact, indexed by its position in the raw
    /// list, or `no_plane`.
    plane_of: std.ArrayList(u8) = .empty,
    /// Raw contact indices of the group being selected from.
    group: std.ArrayList(u32) = .empty,

    pub const empty: Manifolds = .{};

    /// Reserve every buffer `reduce` writes into.
    ///
    /// Errors: `error.OutOfMemory`.
    pub fn reserve(self: *Manifolds, gpa: std.mem.Allocator) !void {
        try self.items.ensureTotalCapacity(gpa, config.budget.manifolds);
        try self.points.ensureTotalCapacity(gpa, config.budget.manifold_points);
        try self.plane_of.ensureTotalCapacity(gpa, config.budget.contacts);
        try self.group.ensureTotalCapacity(gpa, config.budget.contacts);
    }

    pub fn deinit(self: *Manifolds, gpa: std.mem.Allocator) void {
        self.items.deinit(gpa);
        self.points.deinit(gpa);
        self.plane_of.deinit(gpa);
        self.group.deinit(gpa);
        self.* = undefined;
    }
};

/// Whether `chosen` already holds raw contact index `g`.
fn chosenAlready(chosen: []const u32, g: u32) bool {
    for (chosen) |c| {
        if (c == g) return true;
    }
    return false;
}

/// Twice the area of triangle `a`,`b`,`c`, squared, in m^4.
///
/// Monotone in the area, so it orders candidates the way the area does without
/// a square root.
fn spread(a: Vec3, b: Vec3, c: Vec3) f32 {
    return b.sub(a).cross(c.sub(a)).lenSq();
}

/// Total order on identities: face, then cell, lexicographically.
fn idLess(a: PointId, b: PointId) bool {
    if (a.face != b.face) return a.face < b.face;
    if (a.cell.x != b.cell.x) return a.cell.x < b.cell.x;
    if (a.cell.y != b.cell.y) return a.cell.y < b.cell.y;
    return a.cell.z < b.cell.z;
}

/// Which `config.manifold_depth_tolerance` band a separation falls in.
fn depthBand(separation: f32) i32 {
    return @intFromFloat(@floor(separation / config.manifold_depth_tolerance));
}

/// The contact of `group` deepest into the other body.
///
/// Separations within `config.manifold_depth_tolerance` of each other count as
/// equal and are ordered by identity, so a flat face whose contacts differ only
/// by solver noise picks the same point every frame instead of flickering
/// between points and warm starting none of them.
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
/// Zero when `q` lies on `w`'s side of the edge and so adds nothing: a point
/// inside the triangle must not score as if it widened it.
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

/// Choose the points of one plane group that reach the solver.
///
///   group:  raw contact indices sharing a plane, in raw list order, non-empty
///   chosen: filled with the survivors
///
/// Returns how many were written. A group of at most `max_manifold_points`
/// contacts keeps every one; a larger one keeps the deepest contact -- ties
/// within `config.manifold_depth_tolerance` broken by identity -- then the
/// point furthest from it, then the point spanning the widest triangle, then
/// the point adding the most area to that triangle.
///
/// The survivors come back in contact list order, not in the order they were
/// chosen. The solver is sequential, so the order it visits a plane's points in
/// is part of the result: visiting opposite corners in succession rocks a
/// resting body where a sweep across the patch does not.
///
/// Complexity: four scans of `group`, then a sort of at most
/// `max_manifold_points` indices.
fn selectPoints(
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

/// Select `group`'s points, warm start them, and append them as one manifold.
///
/// Records a budget overrun in `stats` and appends nothing rather than failing,
/// per AGENTS.md invariant 4.
fn emitManifold(
    slice: List.Slice,
    out: *Manifolds,
    cache: *const Cache,
    stats: *Reduction,
    plane: Plane,
    group: []const u32,
) void {
    if (group.len == 0) return;
    var chosen: [max_manifold_points]u32 = undefined;
    const kept = selectPoints(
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
/// Measured to the contact point rather than to the other body's face, which
/// differs by one `voxelExtent` -- a constant for a given pair and axis, so two
/// contacts on one face still agree.
fn planeOfContact(normal: Vec3, point: Vec3, separation: f32) Plane {
    return .{ .normal = normal, .offset = point.dot(normal) - separation };
}

/// Reduce the contacts of one body pair, occupying raw indices `[from, to)`.
///
/// Groups them by plane in first-appearance order, emits one manifold per
/// plane, then emits each contact that matched no plane as a manifold of its
/// own.
fn reducePair(
    slice: List.Slice,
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

/// Coalesce a frame's per-voxel contacts into per-plane manifolds.
///
///   raw:   this frame's contacts, from `generate`; read, never written
///   out:   cleared and refilled; `out.points` is what the solver is given
///   cache: the previous frame's impulses, used to warm start the points kept
///
/// Two contacts share a plane when their normals agree to
/// `config.manifold_normal_cos` and their plane offsets to
/// `config.manifold_plane_tolerance`. A group of at most `max_manifold_points`
/// contacts, and a contact that matched no group once its pair held
/// `max_planes_per_pair` of them, keep every point and are counted in
/// `Reduction.unreduced`; nothing is force-fitted onto a plane it does not lie
/// on.
///
/// A pair's contacts are consecutive in `raw`, so pairs are found by scanning
/// runs of equal handles; a pair arriving split across runs is reduced run by
/// run, which costs reduction, not correctness.
///
/// Grouping order, selection and output order follow from the contact data
/// alone, so identical input gives identical output whatever produced it.
///
/// Manifolds past `config.budget.manifolds` and points past
/// `config.budget.manifold_points` are dropped and counted, per AGENTS.md
/// invariant 4.
///
/// Complexity: O(contacts * planes per pair) to group, plus four scans of each
/// group to select.
///
/// Allocation: none, given `Manifolds.reserve`. Errors: none.
///
/// Thread safety: single-threaded.
pub fn reduce(raw: *const List, out: *Manifolds, cache: *const Cache) Reduction {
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

const testing = std.testing;
const Chunk = @import("../voxel/Chunk.zig");
const edit = @import("../voxel/edit.zig");

const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    contacts: List = .empty,
    manifolds: Manifolds = .empty,
    cache: Cache = .{},
    tree: Bvh = .{},

    fn deinit(self: *Fixture, gpa: std.mem.Allocator) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(gpa);
        self.bodies.deinit(gpa);
        self.contacts.deinit(gpa);
        self.manifolds.deinit(gpa);
        self.cache.deinit(gpa);
        self.tree.deinit(gpa);
        self.pool.deinit(gpa);
    }

    /// Generate this frame's contacts, then reduce them into `manifolds`.
    fn frame(self: *Fixture, gpa: std.mem.Allocator) !Reduction {
        _ = try self.run(gpa);
        try self.manifolds.reserve(gpa);
        return reduce(&self.contacts, &self.manifolds, &self.cache);
    }

    /// One frame, with the previous frame's impulses captured first so the next
    /// reduction warm starts from them.
    fn frameWarm(self: *Fixture, gpa: std.mem.Allocator) !Reduction {
        try self.cache.capture(gpa, &self.manifolds.points);
        return self.frame(gpa);
    }

    /// Index the bodies as they are now, then generate their contacts.
    fn run(self: *Fixture, gpa: std.mem.Allocator) !Stats {
        try self.tree.reserve(gpa);
        self.tree.clear();
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            const box = e.ptr.worldAabb() orelse continue;
            self.tree.add(box, e.id.index);
        }
        _ = self.tree.build();
        return generate(&self.bodies, &self.tree, &self.contacts, gpa);
    }

    fn addBox(self: *Fixture, gpa: std.mem.Allocator, kind: Body.Kind, lo: IVec3, hi: IVec3) !Body.Id {
        return self.addBoxOf(gpa, kind, lo, hi, material.concrete);
    }

    fn addBoxOf(self: *Fixture, gpa: std.mem.Allocator, kind: Body.Kind, lo: IVec3, hi: IVec3, mat: u8) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try edit.fillBox(gpa, &body, lo, hi, mat);
        try body.refresh(gpa);
        return try self.bodies.add(gpa, body);
    }
};

/// The `(a, b)` pairs an all-pairs scan in slot order would hand the
/// narrowphase, appended to `out`.
fn scanPairs(f: *Fixture, out: *std.ArrayList([2]Body.Id), gpa: std.mem.Allocator) !void {
    for (0..f.bodies.slotCount()) |slot| {
        const a = f.bodies.atSlot(slot) orelse continue;
        if (a.kind != .dynamic or a.asleep) continue;
        const a_box = a.worldAabb() orelse continue;
        const a_id = f.bodies.idAt(slot);

        var it = f.bodies.iterator();
        while (it.next()) |e| {
            if (e.id.eql(a_id)) continue;
            const b = e.ptr;
            if (b.kind == .sensor) continue;
            if (b.kind == .dynamic and b.asleep and a.asleep) continue;
            const b_box = b.worldAabb() orelse continue;
            if (!a_box.overlaps(b_box)) continue;
            try out.append(gpa, .{ a_id, e.id });
        }
    }
}

test "the tree broadphase hands over the pairs an all-pairs scan would, in order" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.addBox(gpa, .static, IVec3.init(-4, -2, -4), IVec3.init(12, -1, 12));
    var i: i32 = 0;
    while (i < 6) : (i += 1) {
        const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
        const body = f.bodies.get(id).?;
        body.pos = Vec3.init(@as(f32, @floatFromInt(i)) * 0.22, 0.05, 0.03);
    }
    const sensor = try f.addBox(gpa, .sensor, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(sensor).?.pos = Vec3.init(0.3, 0.05, 0.03);

    var expected: std.ArrayList([2]Body.Id) = .empty;
    defer expected.deinit(gpa);
    try scanPairs(&f, &expected, gpa);
    try testing.expect(expected.items.len > 6);

    _ = try f.run(gpa);

    var seen: std.ArrayList([2]Body.Id) = .empty;
    defer seen.deinit(gpa);
    const slice = f.contacts.slice();
    for (0..f.contacts.len) |c| {
        const contact = slice.get(c);
        if (contact.b.isNone()) continue;
        const pair: [2]Body.Id = .{ contact.a, contact.b };
        if (seen.items.len > 0 and std.meta.eql(seen.items[seen.items.len - 1], pair)) continue;
        try seen.append(gpa, pair);
    }

    var at: usize = 0;
    for (expected.items) |pair| {
        if (at < seen.items.len and std.meta.eql(seen.items[at], pair)) at += 1;
    }
    try testing.expectEqual(seen.items.len, at);
}

test "a voxel resting below the ground plane generates upward contacts" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    f.bodies.get(id).?.pos.y -= config.voxel_size;

    const stats = try f.run(gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    var penetrating: u32 = 0;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        try testing.expect(c.b.isNone());
        try testing.expect(c.normal.eqlApprox(Vec3.init(0, 1, 0), 1e-6));
        try testing.expect(c.separation < speculative_margin);
        if (c.separation < 0) penetrating += 1;
    }
    try testing.expect(penetrating > 0);
}

test "a box clear of the ground generates nothing" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    f.bodies.get(id).?.pos.y += 10;

    const stats = try f.run(gpa);
    try testing.expectEqual(@as(u32, 0), stats.generated);
}

test "static bodies never act as the moving side" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .static, IVec3.zero, IVec3.init(3, 3, 3));
    f.bodies.get(id).?.pos.y -= 1.0;

    const stats = try f.run(gpa);
    try testing.expectEqual(@as(u32, 0), stats.generated);
}

test "a dynamic box resting on a static box gets upward normals" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.addBox(gpa, .static, IVec3.init(0, 0, 0), IVec3.init(9, 3, 9));
    const dyn = try f.addBox(gpa, .dynamic, IVec3.init(2, 4, 2), IVec3.init(5, 6, 5));
    f.bodies.get(dyn).?.pos.y -= config.voxel_size * 0.6;

    const stats = try f.run(gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    var found_up: u32 = 0;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        if (c.b.isNone()) continue;
        try testing.expect(c.normal.y > 0.9);
        found_up += 1;
    }
    try testing.expect(found_up > 0);
}

test "interior voxels of a thick body produce no contact direction" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    var body = Body.init(&f.pool, .static);
    _ = try edit.fillBox(gpa, &body, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), material.concrete);
    try body.refresh(gpa);

    const deep = body.voxelCenterWorld(IVec3.init(5, 5, 5));
    try testing.expect(probe(&body, deep) == null);

    const shallow = body.voxelCenterWorld(IVec3.init(5, 9, 5));
    const hit = probe(&body, shallow).?;
    try testing.expect(hit.normal.y > 0.9);
    try testing.expect(hit.distance < 0);

    const above = body.voxelCenterWorld(IVec3.init(5, 10, 5));
    const gap = probe(&body, above).?;
    try testing.expect(gap.normal.y > 0.9);
    try testing.expect(gap.distance > 0);

    try testing.expect(probe(&body, Vec3.init(50, 50, 50)) == null);

    body.deinit(gpa);
}

test "a voxel's extent grows with how far the body is turned" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    var body = Body.init(&f.pool, .dynamic);
    defer body.deinit(gpa);
    _ = try edit.fillBox(gpa, &body, IVec3.zero, IVec3.zero, material.concrete);
    try body.refresh(gpa);

    const up = Vec3.init(0, 1, 0);
    try testing.expectApproxEqAbs(half, voxelExtent(&body, up), 1e-6);

    body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 0, 1), std.math.pi / 4.0);
    try testing.expectApproxEqAbs(half * @sqrt(2.0), voxelExtent(&body, up), 1e-6);

    body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 0, 1), std.math.pi / 2.0);
    try testing.expectApproxEqAbs(half, voxelExtent(&body, up), 1e-6);

    body.rot = math.Quat.fromAxisAngle(Vec3.init(1, 0, 0), 0.7);
    const tilted = voxelExtent(&body, up);
    try testing.expect(tilted > half);
    try testing.expect(tilted <= half * @sqrt(3.0) + 1e-6);
}

test "a turned voxel meets the ground on its corner, not its centre" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.zero);
    const body = f.bodies.get(id).?;
    body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 0, 1), std.math.pi / 4.0);
    body.pos.y = half;

    var stats: Stats = .{};
    try groundContacts(&f.contacts, gpa, &stats, config.budget.contacts, id, body);

    try testing.expect(f.contacts.len > 0);
    const seps = f.contacts.slice().items(.separation);
    try testing.expectApproxEqAbs(half - half * @sqrt(2.0), seps[0], 1e-6);
}

test "the ground separation follows the corner at every angle" {
    const gpa = testing.allocator;
    const angles = [_]f32{ 0.0, 0.2, 0.5, 0.9, std.math.pi / 4.0, 1.2 };
    for (angles) |angle| {
        var f: Fixture = .{};
        defer f.deinit(gpa);

        const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.zero);
        const body = f.bodies.get(id).?;
        body.rot = math.Quat.fromAxisAngle(Vec3.init(0, 0, 1), angle);
        body.pos.y = half;

        var stats: Stats = .{};
        try groundContacts(&f.contacts, gpa, &stats, config.budget.contacts, id, body);

        const reach = half * (@abs(@sin(angle)) + @abs(@cos(angle)));
        const seps = f.contacts.slice().items(.separation);
        try testing.expectApproxEqAbs(half - reach, seps[0], 1e-6);
    }
}

test "contact budget drops rather than failing" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(31, 1, 31));
    f.bodies.get(id).?.pos.y -= 0.5;

    var stats: Stats = .{};
    const cap = config.budget.contacts;
    try f.contacts.ensureTotalCapacity(gpa, cap);
    while (f.contacts.len < cap) {
        f.contacts.appendAssumeCapacity(.{
            .a = id,
            .b = ground,
            .id = .{ .a = id, .b = ground, .face = ground_face, .cell = IVec3.zero },
            .point = .zero,
            .normal = Vec3.init(0, 1, 0),
            .anchor_a = .zero,
            .anchor_b = .zero,
            .separation = -0.01,
            .friction = 0,
            .restitution = 0,
            .approach_velocity = 0,
        });
    }
    try push(&f.contacts, gpa, &stats, config.budget.contacts, .{
        .a = id,
        .b = ground,
        .id = .{ .a = id, .b = ground, .face = ground_face, .cell = IVec3.zero },
        .point = .zero,
        .normal = Vec3.init(0, 1, 0),
        .anchor_a = .zero,
        .anchor_b = .zero,
        .separation = -0.01,
        .friction = 0,
        .restitution = 0,
        .approach_velocity = 0,
    });
    try testing.expectEqual(@as(u32, 1), stats.dropped);
    try testing.expectEqual(@as(u32, 0), stats.generated);
    try testing.expectEqual(cap, f.contacts.len);
}

test "a ground contact carries the body's own coefficients" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBoxOf(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1), material.wood);
    f.bodies.get(id).?.pos.y -= config.voxel_size;

    const stats = try f.run(gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    const wood = material.get(material.wood).contact;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        try testing.expect(c.b.isNone());
        try testing.expectEqual(wood.friction, c.friction);
        try testing.expectEqual(wood.restitution, c.restitution);
    }
}

test "a contact between two materials carries the combined pair" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const floor = try f.addBoxOf(gpa, .static, IVec3.init(-2, -2, -2), IVec3.init(4, -1, 4), material.wood);
    f.bodies.get(floor).?.pos.y += 1.0;

    const box = try f.addBoxOf(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1), material.concrete);
    f.bodies.get(box).?.pos = Vec3.init(0.1, 1.0 - config.voxel_size * 1.5, 0.1);

    const stats = try f.run(gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    var pairs: u32 = 0;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        if (c.b.isNone()) continue;
        pairs += 1;
        try testing.expectEqual(material.contact.friction(material.concrete, material.wood), c.friction);
        try testing.expectEqual(material.contact.restitution(material.concrete, material.wood), c.restitution);
    }
    try testing.expect(pairs > 0);
}

// -- reduction ---------------------------------------------------------------

/// A contact carrying only what `reduce` reads, for tests that need a contact
/// list rather than a pair of bodies.
fn synthetic(a: Body.Id, b: Body.Id, cell: IVec3, point: Vec3, normal: Vec3, separation: f32) Contact {
    return .{
        .a = a,
        .b = b,
        .id = .{ .a = a, .b = b, .face = ground_face, .cell = cell },
        .point = point,
        .normal = normal,
        .anchor_a = .zero,
        .anchor_b = .zero,
        .separation = separation,
        .friction = 0,
        .restitution = 0,
        .approach_velocity = 0,
    };
}

/// A handle standing for body number `i`, for synthetic contacts.
fn handle(i: u24) Body.Id {
    return .{ .index = i, .gen = 0 };
}

/// The identities of every manifold point, in order.
fn pointIds(f: *Fixture, out: *std.ArrayList(PointId), gpa: std.mem.Allocator) !void {
    out.clearRetainingCapacity();
    const ids = f.manifolds.points.slice().items(.id);
    for (ids) |id| try out.append(gpa, id);
}

test "a flat resting face reduces to the four corners of its patch" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    const r = try f.frame(gpa);
    try testing.expectEqual(@as(usize, 9), f.contacts.len);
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

    _ = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(3, 3, 3));
    f.bodies.get(box).?.pos = Vec3.init(1.0, 0.38, 1.0);

    _ = try f.frame(gpa);
    const raw = f.contacts.slice().items(.point);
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

    var corner = Body.init(&f.pool, .static);
    _ = try edit.fillBox(gpa, &corner, IVec3.init(0, 0, 0), IVec3.init(19, 1, 19), material.concrete);
    _ = try edit.fillBox(gpa, &corner, IVec3.init(0, 2, 0), IVec3.init(1, 9, 19), material.concrete);
    try corner.refresh(gpa);
    _ = try f.bodies.add(gpa, corner);

    const box = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(box).?.pos = Vec3.init(0.33, 0.33, 1.0);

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
        try f.contacts.append(gpa, synthetic(a, b, IVec3.init(@intCast(i), 0, 0), Vec3.init(x, y, 0), up, -0.001));
    }

    const r = reduce(&f.contacts, &f.manifolds, &f.cache);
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
        try f.contacts.append(gpa, synthetic(handle(1), handle(2), IVec3.init(@intCast(i), 0, 0), Vec3.init(x, 1.0, 0), up, -0.001));
    }

    const r = reduce(&f.contacts, &f.manifolds, &f.cache);
    try testing.expectEqual(@as(u32, 1), r.manifolds);
    try testing.expectEqual(@as(u32, 3), r.points);
    try testing.expectEqual(@as(u32, 3), r.unreduced);
}

test "reduction gives the same manifolds every run" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    var i: i32 = 0;
    while (i < 4) : (i += 1) {
        const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
        f.bodies.get(id).?.pos = Vec3.init(@as(f32, @floatFromInt(i)) * 0.31 + 1.0, 0.33, 1.0);
    }

    const first = try f.frame(gpa);
    var ids: std.ArrayList(PointId) = .empty;
    defer ids.deinit(gpa);
    try pointIds(&f, &ids, gpa);
    var manifolds: std.ArrayList(Manifold) = .empty;
    defer manifolds.deinit(gpa);
    try manifolds.appendSlice(gpa, f.manifolds.items.items);

    for (0..4) |_| {
        const again = reduce(&f.contacts, &f.manifolds, &f.cache);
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

    _ = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    _ = try f.frame(gpa);
    var before: std.ArrayList(PointId) = .empty;
    defer before.deinit(gpa);
    try pointIds(&f, &before, gpa);
    try testing.expectEqual(@as(usize, 4), before.items.len);

    for (0..4) |_| {
        f.bodies.get(box).?.pos.x += config.voxel_size * 0.1;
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

    _ = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    _ = try f.frame(gpa);
    var before: std.ArrayList(PointId) = .empty;
    defer before.deinit(gpa);
    try pointIds(&f, &before, gpa);
    try testing.expect(before.items.len > 0);

    f.bodies.get(box).?.asleep = true;
    const asleep = try f.frame(gpa);
    try testing.expectEqual(@as(u32, 0), asleep.points);

    f.bodies.get(box).?.wake();
    _ = try f.frame(gpa);
    const now = f.manifolds.points.slice().items(.id);
    try testing.expectEqual(before.items.len, now.len);
    for (before.items, now) |a, b| try testing.expect(std.meta.eql(a, b));
}

test "destroying a voxel beside the patch leaves the manifold's identities alone" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const floor = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    _ = try f.frame(gpa);
    var before: std.ArrayList(PointId) = .empty;
    defer before.deinit(gpa);
    try pointIds(&f, &before, gpa);
    try testing.expectEqual(@as(usize, 4), before.items.len);

    const beside = f.bodies.get(floor).?.worldToVoxel(Vec3.init(1.0 + config.voxel_size * 4, 0.15, 1.0));
    _ = try edit.fillBox(gpa, f.bodies.get(floor).?, beside, beside, material.air);
    try f.bodies.get(floor).?.refresh(gpa);

    _ = try f.frame(gpa);
    const now = f.manifolds.points.slice().items(.id);
    try testing.expectEqual(before.items.len, now.len);
    for (before.items, now) |a, b| try testing.expect(std.meta.eql(a, b));
}

test "a kept point warm starts from the previous frame" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    const cold = try f.frame(gpa);
    try testing.expectEqual(@as(u32, 0), cold.warm_started);

    const impulses = f.manifolds.points.slice().items(.normal_impulse);
    for (impulses) |*p| p.* = 7.5;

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

    _ = try f.addBox(gpa, .static, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50));
    const box = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(box).?.pos = Vec3.init(1.0, 0.33, 1.0);

    _ = try f.frame(gpa);
    for (f.manifolds.points.slice().items(.normal_impulse)) |*p| p.* = 7.5;
    try f.cache.capture(gpa, &f.manifolds.points);

    const fragment = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(fragment).?.pos = f.bodies.get(box).?.pos;
    var old = f.bodies.remove(gpa, box).?;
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
    try f.contacts.ensureTotalCapacity(gpa, pairs);
    for (0..pairs) |i| {
        const a = handle(@intCast(i % 4096));
        const b = handle(@intCast(4096 + i / 4096));
        f.contacts.appendAssumeCapacity(synthetic(a, b, IVec3.init(@intCast(i), 0, 0), Vec3.init(0, 1, 0), up, -0.001));
    }

    const r = reduce(&f.contacts, &f.manifolds, &f.cache);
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
    try f.contacts.ensureTotalCapacity(gpa, groups * 5);
    for (0..groups) |g| {
        const a = handle(@intCast(g % 4096));
        const b = handle(@intCast(4096 + g / 4096));
        for (0..5) |k| {
            const at = Vec3.init(@floatFromInt(k), 1.0, @floatFromInt(k % 2));
            f.contacts.appendAssumeCapacity(synthetic(a, b, IVec3.init(@intCast(k), 0, 0), at, up, -0.001));
        }
    }

    const r = reduce(&f.contacts, &f.manifolds, &f.cache);
    try testing.expectEqual(@as(u32, config.budget.manifold_points), r.points);
    try testing.expectEqual(@as(u32, 8), r.points_dropped);
    try testing.expectEqual(@as(u32, 2), r.manifolds_dropped);
}
