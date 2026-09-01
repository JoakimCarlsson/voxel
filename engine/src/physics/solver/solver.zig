//! Rigid body contact solver: substepped sequential impulses, one island at a
//! time.
//!
//!   constraint      the friction basis, effective masses, arm, compliance
//!   integrate       gravity and the transform, once per substep
//!   contact_solve   warm starting, and one pass over the contacts
//!   restitution     the bounce pass, once per frame
//!   sleep           the sleep check, once per frame
//!
//! # The frame
//!
//! One frame of `dt` is divided into `config.substeps` substeps. Each substep
//! integrates velocity, warm starts every contact from its accumulated impulse,
//! solves every contact once against the transforms as they are at that instant,
//! then integrates position. After the substeps, one relax pass re-solves with
//! the positional bias disabled, then the restitution pass rebounds the contacts
//! that bounce, and the sleep check runs.
//!
//! The substeps run per island rather than per frame: `physics/dynamics/island.zig`
//! groups the contacts into sets that share no body, and each set is carried
//! through the substep loop on its own, in any order.
//!
//! # What it is given
//!
//! The contacts are `collision/manifold/reduce.zig`'s manifold points, not the raw
//! per-voxel list.
//!
//! Preconditions:
//!   - the narrowphase has run for this frame, against these bodies
//!   - reduction has coalesced that list; the solver is given its manifold
//!     points, and the order they arrive in is part of the result
//!   - `island.build` has run for that same list
//!   - every body's mass properties are current (`Body.refresh`)
//!
//! Friction and restitution come from the contact, not from a global constant.
//! See `voxel/material.zig`.
//!
//! Mutates: `Body.vel`, `Body.omega`, `Body.pos`, `Body.rot`, `Body.asleep`,
//! `Body.sleep_timer`, and the accumulated impulses in the contact list. Static
//! bodies are never moved.
//!
//! Units: metres, seconds, kilograms. Impulses are N.s.
//!
//! Allocation: none. Errors: none.
//!
//! Thread safety: `step` is single-threaded. `stepThreaded` solves islands
//! concurrently; no dynamic body belongs to two islands, and a static body is
//! read by any number of them and written by none.
const std = @import("std");
const config = @import("core").constants;
const island = @import("../dynamics/island.zig");
const profile = @import("core").profile;
const Body = @import("../body/rigid_body.zig");
const Contact = @import("../collision/narrowphase/contact.zig");

pub const constraint = @import("../constraints/contact_constraint.zig");
pub const integrate = @import("../dynamics/integrate.zig");
pub const contact_solve = @import("contact_solve.zig");
pub const restitution = @import("restitution.zig");
pub const sleep = @import("../dynamics/sleep.zig");

const Soft = constraint.Soft;

/// Contacts a task must be given before it is worth starting.
const min_contacts_per_task: u32 = 64;

/// Per-frame solver results, for diagnostics and for the caller's frame stats.
pub const Stats = struct {
    /// Dynamic bodies still simulating after the sleep check.
    awake: u32 = 0,
    /// Dynamic bodies asleep after the sleep check.
    asleep: u32 = 0,
    /// Manifold points the solver was given.
    contacts: u32 = 0,
    /// Deepest penetration seen at any contact during any substep, in metres.
    /// Should stay near zero; a growing value means the solver is losing.
    max_penetration: f32 = 0,
};

/// Advance one island through the whole frame.
///
///   index: island to advance, into `set`
///   dt:    frame length in seconds, > 0
///   stats: `max_penetration` is raised in place
///
/// Touches no body outside the island, except to read a static one.
fn solveIsland(
    bodies: *Body.Map,
    list: *Contact.List,
    set: *island.Set,
    index: usize,
    dt: f32,
    stats: *Stats,
) void {
    const order = set.contactsOf(index);
    const members = set.membersOf(index);

    const h = dt / @as(f32, @floatFromInt(config.substeps));
    const inv_h = if (h > 0) 1.0 / h else 0;
    const soft = Soft.make(config.contact_hertz, config.contact_damping, h);
    const inertia = set.solver_inertia.items;

    for (0..config.substeps) |_| {
        integrate.velocities(bodies, members, h);
        contact_solve.prepareInertia(bodies, members, inertia);
        contact_solve.warmStartPrepared(bodies, list, order, inertia);
        contact_solve.solvePrepared(bodies, list, order, inv_h, soft, true, stats, inertia);
        integrate.positions(bodies, members, h);
    }

    contact_solve.prepareInertia(bodies, members, inertia);
    contact_solve.solvePrepared(bodies, list, order, inv_h, Soft.rigid, false, stats, inertia);
    restitution.applyPrepared(bodies, list, order, inertia);
}

/// Advance the bodies by one frame, one island at a time.
///
///   bodies: every body in the world; static bodies are read but not moved
///   list:   this frame's manifold points, from `collision/manifold/reduce.zig`
///   set:    the partition of `list`, from `island.build`
///   dt:     frame length in seconds, > 0
///
/// Returns per-frame counts and the worst penetration observed.
///
/// Allocation-free and error-free: the contact list is sized in `World.init`.
///
/// Complexity: O(substeps * contacts + bodies).
pub fn step(bodies: *Body.Map, list: *Contact.List, set: *island.Set, dt: f32) Stats {
    const zone = profile.begin(.solve);
    defer zone.end();

    var stats: Stats = .{ .contacts = @intCast(list.len) };
    for (0..set.count()) |i| solveIsland(bodies, list, set, i, dt, &stats);
    sleep.update(bodies, dt, &stats);
    return stats;
}

/// Advance every `stride`-th island starting at `first`, then merge the
/// profiler's thread-local counters.
fn islandTask(
    bodies: *Body.Map,
    list: *Contact.List,
    set: *island.Set,
    first: u32,
    stride: u32,
    dt: f32,
    stats: *Stats,
) void {
    var i: usize = first;
    while (i < set.count()) : (i += stride) solveIsland(bodies, list, set, i, dt, stats);
    profile.flushThread();
}

/// `step`, with the islands spread over `workers` tasks.
///
///   io:      task runner; the calling thread runs one share itself
///   workers: tasks to fan out into, clamped to [1, `config.max_workers`]
///
/// Returns what `step` returns for the same inputs. The sleep pass stays on the
/// calling thread.
///
/// Uses fewer tasks than it was given, and runs on the calling thread alone,
/// unless each task gets an island of its own with `min_contacts_per_task`
/// contacts in it, and the islands beside the largest add up to that much
/// again. A frame whose contacts nearly all sit in one island therefore runs
/// serially however many workers it is given; `largest_island_fraction` reports
/// that case.
pub fn stepThreaded(
    bodies: *Body.Map,
    list: *Contact.List,
    set: *island.Set,
    dt: f32,
    io: std.Io,
    workers: u32,
) Stats {
    const zone = profile.begin(.solve);
    defer zone.end();

    const total: u32 = @intCast(list.len);
    const outside_largest = total - set.largest();
    const useful = @max(1, total / min_contacts_per_task);
    const n: u32 = @min(@min(@max(workers, 1), config.max_workers), @min(@as(u32, @intCast(set.count())), useful));
    var stats: Stats = .{ .contacts = total };
    if (n <= 1 or outside_largest < min_contacts_per_task) {
        for (0..set.count()) |i| solveIsland(bodies, list, set, i, dt, &stats);
        sleep.update(bodies, dt, &stats);
        return stats;
    }

    var shares: [config.max_workers]Stats = @splat(.{});
    var group: std.Io.Group = .init;
    for (1..n) |i| {
        group.async(io, islandTask, .{ bodies, list, set, @as(u32, @intCast(i)), n, dt, &shares[i] });
    }
    islandTask(bodies, list, set, 0, n, dt, &shares[0]);
    group.await(io) catch {};

    for (shares[0..n]) |share| {
        stats.max_penetration = @max(stats.max_penetration, share.max_penetration);
    }
    sleep.update(bodies, dt, &stats);
    return stats;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const manifold = @import("../collision/manifold/manifold.zig");
const material = @import("voxel").material;
const math = @import("core").math;
const narrowphase = @import("../collision/narrowphase/narrowphase.zig");
const Bvh = @import("../collision/broadphase/bvh.zig");
const Cache = @import("../collision/manifold/cache.zig");
const Chunk = @import("voxel").Chunk;

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

test "every solver module is referenced, so its tests are in the test binary" {
    _ = constraint;
    _ = integrate;
    _ = contact_solve;
    _ = restitution;
    _ = sleep;
}

/// A whole frame of the physics stack, without a `World`: index, generate,
/// reduce, partition, solve, capture.
const Sim = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    list: Contact.List = .empty,
    cache: Cache = .{},
    set: island.Set = .empty,
    tree: Bvh = .{},
    manifolds: manifold.Manifolds = .empty,
    gpa: std.mem.Allocator,

    fn deinit(self: *Sim) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(self.gpa);
        self.bodies.deinit(self.gpa);
        self.list.deinit(self.gpa);
        self.manifolds.deinit(self.gpa);
        self.cache.deinit(self.gpa);
        self.set.deinit(self.gpa);
        self.tree.deinit(self.gpa);
        self.pool.deinit(self.gpa);
    }

    fn addBox(self: *Sim, kind: Body.Kind, lo: IVec3, hi: IVec3) !Body.Id {
        return self.addBoxOf(kind, lo, hi, material.concrete);
    }

    fn addBoxOf(self: *Sim, kind: Body.Kind, lo: IVec3, hi: IVec3, mat: u8) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try body.fillBox(self.gpa, lo, hi, mat);
        try body.refresh(self.gpa);
        return try self.bodies.add(self.gpa, body);
    }

    fn frame(self: *Sim) !Stats {
        try self.tree.reserve(self.gpa);
        self.tree.clear();
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            const box = e.ptr.worldAabb() orelse continue;
            self.tree.add(box, e.id.index);
        }
        _ = self.tree.build();
        _ = try narrowphase.generate(&self.bodies, &self.tree, &self.list, self.gpa);
        try self.manifolds.reserve(self.gpa);
        _ = manifold.reduce(&self.list, &self.manifolds, &self.cache);
        try island.build(&self.set, self.gpa, &self.bodies, &self.manifolds.points);
        const st = step(&self.bodies, &self.manifolds.points, &self.set, config.dt);
        try self.cache.capture(self.gpa, &self.manifolds.points);
        return st;
    }

    fn run(self: *Sim, frames: usize) !Stats {
        var last: Stats = .{};
        for (0..frames) |_| last = try self.frame();
        return last;
    }
};

/// Deepest point of `id`'s voxels below the ground plane, in metres. Zero when
/// nothing crosses it.
///
/// Measured from the eight corners of each surface voxel's cube, so the answer
/// does not depend on the collision model under test.
fn sunkBelowGround(sim: *Sim, id: Body.Id) f32 {
    const body = sim.bodies.get(id).?;
    const h = config.voxel_size * 0.5;
    var worst: f32 = 0;
    for (body.surface.items) |v| {
        const c = Body.voxelCenter(v);
        for (0..8) |i| {
            const corner = Vec3.init(
                if (i & 1 != 0) c.x + h else c.x - h,
                if (i & 2 != 0) c.y + h else c.y - h,
                if (i & 4 != 0) c.z + h else c.z - h,
            );
            worst = @min(worst, body.localToWorld(corner).y);
        }
    }
    return -worst;
}

/// How squarely `id` sits against the ground: 1 when one of its own axes points
/// straight up, falling off as it leans.
fn faceAlignment(sim: *Sim, id: Body.Id) f32 {
    const body = sim.bodies.get(id).?;
    const up = body.dirToLocal(Vec3.init(0, 1, 0));
    return @max(@abs(up.x), @max(@abs(up.y), @abs(up.z)));
}

test "a voxel dropped corner-down settles on a face, not on its corner" {
    const starts = [_]f32{ 0.2, 0.4, 0.6, std.math.pi / 4.0, 1.0, 1.1, 1.3, 1.5 };
    for (starts) |angle| {
        var sim = Sim{ .gpa = testing.allocator };
        defer sim.deinit();

        const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.zero);
        const body = sim.bodies.get(id).?;
        body.rot = math.Quat.fromAxisAngle(Vec3.init(1, 0, 1), angle);
        body.pos.y = 0.5;

        _ = try sim.run(400);

        try testing.expect(sim.bodies.get(id).?.asleep);
        try testing.expect(sunkBelowGround(&sim, id) < 0.002);
        try testing.expect(faceAlignment(&sim, id) > 0.96);
    }
}

test "a single voxel dropped spinning comes to rest and sleeps" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.zero);
    const body = sim.bodies.get(id).?;
    body.pos.y = 0.4;
    body.omega = Vec3.init(-6, -6, -6);

    _ = try sim.run(240);
    const settled = sim.bodies.get(id).?;
    try testing.expect(settled.asleep);
    try testing.expectEqual(@as(f32, 0), settled.omega.len());
}

test "a spinning voxel on the ground never spins itself up" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.zero);
    const body = sim.bodies.get(id).?;
    body.pos.y = config.voxel_size * 0.5;
    body.omega = Vec3.init(0, 8, 0);
    const started = body.omega.len();

    for (0..120) |_| {
        _ = try sim.frame();
        const now = sim.bodies.get(id).?;
        try testing.expect(now.omega.len() <= started + 1e-3);
        try testing.expect(now.vel.len() < 1.0);
    }
}

test "a rolling voxel is brought to a stop" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.zero);
    const body = sim.bodies.get(id).?;
    body.pos.y = config.voxel_size * 0.5;
    body.vel = Vec3.init(1.5, 0, 0);
    body.omega = Vec3.init(0, 0, -1.5 / (config.voxel_size * 0.5));

    _ = try sim.run(300);
    const settled = sim.bodies.get(id).?;
    try testing.expect(settled.asleep);
}

test "a free body falls at gravity" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    sim.bodies.get(id).?.pos.y = 50;
    const y0 = sim.bodies.get(id).?.pos.y;

    _ = try sim.run(60);

    const body = sim.bodies.get(id).?;
    const drop = y0 - body.pos.y;
    try testing.expect(drop > 4.0 and drop < 5.5);
    try testing.expect(body.vel.y < -9.0);
}

test "a body dropped on the ground comes to rest above it and sleeps" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.init(3, 3, 3));
    sim.bodies.get(id).?.pos.y = 2.0;

    _ = try sim.run(400);

    const body = sim.bodies.get(id).?;
    const box = body.worldAabb().?;
    try testing.expect(box.min.y > -config.voxel_size);
    try testing.expect(box.min.y < config.voxel_size);
    try testing.expect(body.asleep);
}

test "a resting stack does not sink or drift" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    _ = try sim.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(19, 5, 19));
    const top = try sim.addBox(.dynamic, IVec3.init(6, 6, 6), IVec3.init(13, 9, 13));

    const start = sim.bodies.get(top).?.pos;
    _ = try sim.run(300);
    const body = sim.bodies.get(top).?;

    try testing.expect(@abs(body.pos.y - start.y) < config.voxel_size);
    try testing.expect(@abs(body.pos.x - start.x) < config.voxel_size);
    try testing.expect(@abs(body.pos.z - start.z) < config.voxel_size);
    try testing.expect(body.asleep);
}

test "static bodies never move" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.static, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5));
    const start = sim.bodies.get(id).?.pos;

    _ = try sim.run(120);

    const body = sim.bodies.get(id).?;
    try testing.expect(body.pos.eqlApprox(start, 0));
    try testing.expect(body.vel.eqlApprox(Vec3.zero, 0));
}

test "friction stops a sliding body" {
    var sim = Sim{ .gpa = testing.allocator };
    defer sim.deinit();

    const id = try sim.addBox(.dynamic, IVec3.zero, IVec3.init(3, 3, 3));
    const body = sim.bodies.get(id).?;
    body.pos.y = 0.2;
    body.vel = Vec3.init(4, 0, 0);

    _ = try sim.run(300);

    const after = sim.bodies.get(id).?;
    try testing.expect(@abs(after.vel.x) < 0.2);
}

test "two bodies differing only in material settle differently" {
    const slid = struct {
        fn run(mat: u8) !f32 {
            var sim = Sim{ .gpa = testing.allocator };
            defer sim.deinit();

            const id = try sim.addBoxOf(.dynamic, IVec3.zero, IVec3.init(3, 3, 3), mat);
            const body = sim.bodies.get(id).?;
            body.pos.y = 0.2;
            body.vel = Vec3.init(4, 0, 0);
            const start = body.pos.x;

            _ = try sim.run(300);
            return sim.bodies.get(id).?.pos.x - start;
        }
    }.run;

    const concrete = try slid(material.concrete);
    const wood = try slid(material.wood);
    try testing.expect(wood > concrete + config.voxel_size);
}

test "a bouncy material rebounds harder than a dead one" {
    const rebound = struct {
        fn run(mat: u8) !f32 {
            var sim = Sim{ .gpa = testing.allocator };
            defer sim.deinit();

            const id = try sim.addBoxOf(.dynamic, IVec3.zero, IVec3.init(1, 1, 1), mat);
            sim.bodies.get(id).?.pos.y = 1.0;

            var best: f32 = 0;
            for (0..120) |_| {
                _ = try sim.frame();
                best = @max(best, sim.bodies.get(id).?.vel.y);
            }
            return best;
        }
    }.run;

    const concrete = try rebound(material.concrete);
    const wood = try rebound(material.wood);
    try testing.expect(wood > concrete + 0.2);
}
