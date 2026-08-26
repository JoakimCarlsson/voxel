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
//! bodies and the warm-start cache from several threads, and each task writes
//! only its own part.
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

pub const Contact = struct {
    a: Body.Id,
    b: Body.Id,
    /// The surface voxel of `a` that produced this contact. Part of the contact
    /// identity, so accumulated impulses can be carried over between frames.
    voxel: IVec3,
    /// World-space centre of `voxel`. The bodies touch `voxelExtent` from it
    /// along `-normal`, which is where the solver applies the impulse.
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
    /// Contacts that inherited impulses from the previous frame.
    warm_started: u32 = 0,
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

/// Impulses carried from one frame to the next, keyed by contact identity.
///
/// A contact is identified by (body a, body b, voxel of a). `generate` seeds a
/// new contact from the matching entry, so a resting contact starts each frame
/// already carrying its load instead of rediscovering it.
///
/// Usage: `generate` reads it; `capture` rewrites it after the solve. Both take
/// an allocator. Entries for contacts that no longer exist are dropped by
/// `capture`.
pub const Cache = struct {
    const Key = struct {
        a: u32,
        b: u32,
        vx: i32,
        vy: i32,
        vz: i32,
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

    fn key(a: Body.Id, b: Body.Id, v: IVec3) Key {
        return .{
            .a = @bitCast(a),
            .b = @bitCast(b),
            .vx = v.x,
            .vy = v.y,
            .vz = v.z,
        };
    }

    fn lookup(self: *const Cache, a: Body.Id, b: Body.Id, v: IVec3) ?Impulses {
        return self.prev.get(key(a, b, v));
    }

    /// Record this frame's solved impulses for the next frame to warm start
    /// from. Contacts that no longer exist simply fall out of the map.
    pub fn capture(self: *Cache, gpa: std.mem.Allocator, list: *const List) !void {
        self.prev.clearRetainingCapacity();
        const slice = list.slice();
        const a_ids = slice.items(.a);
        const b_ids = slice.items(.b);
        const voxels = slice.items(.voxel);
        const normals = slice.items(.normal_impulse);
        const tangents = slice.items(.tangent_impulse);
        for (0..list.len) |i| {
            if (normals[i] == 0 and tangents[i][0] == 0 and tangents[i][1] == 0) continue;
            try self.prev.put(gpa, key(a_ids[i], b_ids[i], voxels[i]), .{
                .normal = normals[i],
                .tangent = tangents[i],
            });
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
///   cache:  previous frame's impulses, used to warm start
///   gpa:    grows `out` if its capacity was not preallocated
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
    cache: *const Cache,
    gpa: std.mem.Allocator,
) !Stats {
    const zone = profile.begin(.narrowphase);
    defer zone.end();

    out.clearRetainingCapacity();
    var stats: Stats = .{};
    try generateSlots(bodies, tree, out, cache, gpa, config.budget.contacts, 0, bodies.slotCount(), &stats);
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
    cache: *const Cache,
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

        try groundContacts(out, gpa, cache, stats, limit, a_id, a);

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
                try push(out, gpa, cache, stats, limit, .{
                    .a = a_id,
                    .b = other_id,
                    .voxel = v,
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
    cache: *const Cache,
    gpa: std.mem.Allocator,
    from: usize,
    to: usize,
    stats: *Stats,
) void {
    generateSlots(bodies, tree, part, cache, gpa, part.capacity, from, to, stats) catch {};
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
    cache: *const Cache,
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
        try generateSlots(bodies, tree, out, cache, gpa, config.budget.contacts, 0, bodies.slotCount(), &stats);
        return stats;
    }

    for (parts[0..split.tasks]) |*part| part.clearRetainingCapacity();
    var shares: [config.max_workers]Stats = @splat(.{});

    var group: std.Io.Group = .init;
    for (1..split.tasks) |i| {
        group.async(io, partTask, .{
            bodies, tree,            &parts[i],           cache,
            gpa,    split.bounds[i], split.bounds[i + 1], &shares[i],
        });
    }
    partTask(bodies, tree, &parts[0], cache, gpa, split.bounds[0], split.bounds[1], &shares[0]);
    group.await(io) catch {};

    for (parts[0..split.tasks], shares[0..split.tasks]) |*part, share| {
        stats.pairs_tested += share.pairs_tested;
        stats.warm_started += share.warm_started;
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
    cache: *const Cache,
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
        try push(out, gpa, cache, stats, limit, .{
            .a = id,
            .b = ground,
            .voxel = v,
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

fn push(out: *List, gpa: std.mem.Allocator, cache: *const Cache, stats: *Stats, limit: usize, c: Contact) !void {
    if (out.len >= limit) {
        stats.dropped += 1;
        return;
    }
    var seeded = c;
    if (cache.lookup(c.a, c.b, c.voxel)) |warm| {
        seeded.normal_impulse = warm.normal;
        seeded.tangent_impulse = warm.tangent;
        stats.warm_started += 1;
    }
    try out.append(gpa, seeded);
    stats.generated += 1;
}

const testing = std.testing;
const Chunk = @import("../voxel/Chunk.zig");
const edit = @import("../voxel/edit.zig");

const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    contacts: List = .empty,
    cache: Cache = .{},
    tree: Bvh = .{},

    fn deinit(self: *Fixture, gpa: std.mem.Allocator) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(gpa);
        self.bodies.deinit(gpa);
        self.contacts.deinit(gpa);
        self.cache.deinit(gpa);
        self.tree.deinit(gpa);
        self.pool.deinit(gpa);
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
        return generate(&self.bodies, &self.tree, &self.contacts, &self.cache, gpa);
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
    try groundContacts(&f.contacts, gpa, &f.cache, &stats, config.budget.contacts, id, body);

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
        try groundContacts(&f.contacts, gpa, &f.cache, &stats, config.budget.contacts, id, body);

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
            .voxel = IVec3.zero,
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
    try push(&f.contacts, gpa, &f.cache, &stats, config.budget.contacts, .{
        .a = id,
        .b = ground,
        .voxel = IVec3.zero,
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
