//! The frame: twelve phases, in one fixed order.
//!
//!   1. kinematic  advance code-driven bodies from their own velocities
//!   2. collapse   relabel every dirty body, split off unsupported components
//!   3. refresh    rebuild derived data for dirty bodies
//!   4. index      rebuild the BVH over body boxes
//!   5. contacts   broadphase and narrowphase
//!   6. reduce     coalesce the per-voxel contacts into per-plane manifolds
//!   7. islands    partition the manifold points into independent groups
//!   8. solve      substepped contact solve, then sleep bookkeeping
//!   9. capture    store impulses for the next frame's warm start
//!  10. impact     break material where a contact exceeded its strength, and
//!                 throw what comes off as rubble
//!  11. debris     merge sleeping rubble, settle supported sleepers to static
//!  12. sensors    list what overlaps each sensor body
//!
//! The phases are separate functions with no interleaving, so the same inputs
//! produce the same outputs. The order is load-bearing; see AGENTS.md
//! invariant 7.
//!
//! # Threading
//!
//! With `World.useThreads` set, the contact and solve phases fan out, barriered
//! at the phase boundary: contacts partitioned by first body, the solve by
//! island, both merged in a fixed order. Reduction stays on the calling thread,
//! on the merged contact list, so what the solver is given cannot depend on how
//! generation fanned out. A threaded frame produces what a single-threaded one
//! produces, bit for bit; see AGENTS.md invariant 8.
//!
//! # Allocation
//!
//! `World.init` reserved every frame-loop budget. `run` still returns an error
//! union because collapse allocates when it creates a fragment or labels a body,
//! and impact allocates when it creates a rubble body; the narrowphase and the
//! solver do not.
//!
//! Thread safety: `run` is called by the thread that owns the world, and joins
//! every worker it starts before it returns.
const std = @import("std");
const collapse_mod = @import("destruction").fracture;
const config = @import("core").constants;
const debris = @import("destruction").debris;
const impact = @import("destruction").impact;
const index = @import("physics").index;
const island = @import("physics").island;
const kinematic = @import("kinematic.zig");
const manifold = @import("physics").manifold;
const narrowphase = @import("physics").narrowphase;
const profile = @import("core").profile;
const sensors = @import("sensors.zig");
const solver = @import("physics").solver;
const Stats = @import("core").Stats;
const World = @import("world.zig");

/// Advance the world by `config.dt`.
///
/// Runs the phases described at the top of this file and returns what happened.
/// Bodies created by collapse are not relabelled again until the following
/// frame, and debris settled or merged at the end of one frame is first seen by
/// the next one.
///
/// Errors: `error.OutOfMemory` from collapse, impact, refresh, or an island
/// partition larger than the reserved budgets.
pub fn run(world: *World) !Stats {
    const zone = profile.begin(.simulate);
    defer zone.end();

    world.physics.in_step = true;
    defer world.physics.in_step = false;

    var stats: Stats = .{ .frame = world.frame };

    kinematic.integrate(world, config.dt);
    try collapseDirty(world, &stats);
    try refreshAll(world);

    const bstats = index.rebuild(&world.physics);
    stats.bvh_nodes = bstats.nodes;
    stats.bvh_depth = bstats.depth;

    try generateContacts(world, &stats);
    reduceContacts(world, &stats);

    try island.build(&world.physics.island_set, world.physics.gpa, &world.physics.bodies, &world.physics.manifolds.points);
    solve(world, &stats);
    try world.physics.cache.capture(world.physics.gpa, &world.physics.manifolds.points);

    try impact.run(&world.physics, &world.scratch, &stats);
    try debris.run(&world.physics, &world.scratch, &stats);
    sensors.update(world, &stats);

    stats.bodies = world.physics.bodies.count();
    stats.dynamic = world.dynamicCount();

    record(stats);
    world.physics.index_stale = true;
    world.frame += 1;
    world.last = stats;
    return stats;
}

/// Relabel every body that has been edited since the last step.
///
/// The dirty set is snapshotted first, because collapse creates bodies and a
/// fragment must not be relabelled again in the frame that produced it.
/// Kinematic and sensor bodies never collapse.
fn collapseDirty(world: *World, stats: *Stats) !void {
    world.scratch.dirty.clearRetainingCapacity();
    var it = world.physics.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind == .kinematic or e.ptr.kind == .sensor) continue;
        if (e.ptr.dirty) try world.scratch.dirty.append(world.physics.gpa, e.id);
    }
    for (world.scratch.dirty.items) |id| try collapse_mod.collapse(&world.physics, id, &world.scratch, stats);
}

/// Rebuild the derived data of every dirty body: mass properties, the surface
/// list, the bounds cache and the chunk mips.
fn refreshAll(world: *World) !void {
    const zone = profile.begin(.refresh);
    defer zone.end();
    var it = world.physics.bodies.iterator();
    while (it.next()) |e| try e.ptr.refresh(world.physics.gpa);
}

fn generateContacts(world: *World, stats: *Stats) !void {
    const cstats = if (world.threads) |t|
        try narrowphase.generateParallel(
            &world.physics.bodies,
            &world.physics.bvh,
            &world.physics.contact_list,
            world.physics.gpa,
            t.io,
            world.contact_scratch.?.parts,
        )
    else
        try narrowphase.generate(&world.physics.bodies, &world.physics.bvh, &world.physics.contact_list, world.physics.gpa);
    stats.contacts_raw = cstats.generated;
    stats.contacts_dropped = cstats.dropped;
}

fn reduceContacts(world: *World, stats: *Stats) void {
    const rstats = manifold.reduce(&world.physics.contact_list, &world.physics.manifolds, &world.physics.cache);
    stats.contacts = rstats.points;
    stats.manifolds = rstats.manifolds;
    stats.contacts_unreduced = rstats.unreduced;
    stats.manifolds_dropped = rstats.manifolds_dropped;
    stats.manifold_points_dropped = rstats.points_dropped;
    stats.warm_started = rstats.warm_started;
}

fn solve(world: *World, stats: *Stats) void {
    const sstats = if (world.threads) |t|
        solver.stepThreaded(
            &world.physics.bodies,
            &world.physics.manifolds.points,
            &world.physics.island_set,
            config.dt,
            t.io,
            t.workers,
        )
    else
        solver.step(&world.physics.bodies, &world.physics.manifolds.points, &world.physics.island_set, config.dt);
    stats.awake = sstats.awake;
    stats.asleep = sstats.asleep;
    stats.max_penetration = sstats.max_penetration;
}

/// Mirror the counters worth watching over time into the profiler.
fn record(stats: Stats) void {
    profile.count(.frames, 1);
    profile.count(.bodies, stats.bodies);
    profile.count(.bodies_dynamic, stats.dynamic);
    profile.count(.bodies_awake, stats.awake);
    profile.count(.contacts_raw, stats.contacts_raw);
    profile.count(.contacts, stats.contacts);
    profile.count(.contacts_dropped, stats.contacts_dropped);
    profile.count(.contacts_warm_started, stats.warm_started);
    profile.count(.manifolds, stats.manifolds);
    profile.count(.contacts_unreduced, stats.contacts_unreduced);
    profile.count(.manifolds_dropped, stats.manifolds_dropped);
    profile.count(.manifold_points_dropped, stats.manifold_points_dropped);
    profile.count(.splits, stats.splits);
    profile.count(.fragments, stats.fragments_created);
    profile.count(.dust_voxels, stats.dust_voxels);
    profile.count(.shed_voxels, stats.shed_voxels);
    profile.count(.impact_sites, stats.impact_sites);
    profile.count(.impact_voxels, stats.impact_voxels);
    profile.count(.impacts_dropped, stats.impacts_dropped);
    profile.count(.impact_debris, stats.debris_created);
    profile.count(.impact_debris_dropped, stats.debris_dropped);
    profile.count(.bodies_settled, stats.bodies_settled);
    profile.count(.bodies_merged, stats.bodies_merged);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("voxel").material;
const math = @import("core").math;
const query = @import("physics").query;
const Body = @import("physics").Body;

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

test "a pile splits into one island per stack" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    try World.testAddPile(&w, 3);

    for (0..30) |_| _ = try w.step();

    try testing.expect(w.physics.island_set.count() > 1);
    var members: usize = 0;
    for (0..w.physics.island_set.count()) |i| members += w.physics.island_set.membersOf(i).len;
    try testing.expectEqual(@as(usize, w.dynamicCount()), members);
    try testing.expect(w.physics.island_set.largest() < w.last.contacts);
}

test "threading the frame changes no result" {
    var serial = try World.init(testing.allocator);
    defer serial.deinit();
    try World.testAddPile(&serial, 3);

    var threaded_io: std.Io.Threaded = .init(testing.allocator, .{});
    defer threaded_io.deinit();

    var parallel = try World.init(testing.allocator);
    defer parallel.deinit();
    try parallel.useThreads(threaded_io.io(), 4);
    try World.testAddPile(&parallel, 3);

    for (0..40) |_| {
        const a = try serial.step();
        const b = try parallel.step();
        try testing.expectEqual(a.contacts, b.contacts);
        try testing.expectEqual(a.contacts_raw, b.contacts_raw);
        try testing.expectEqual(a.manifolds, b.manifolds);
        try testing.expectEqual(a.contacts_unreduced, b.contacts_unreduced);
        try testing.expectEqual(a.warm_started, b.warm_started);
        try testing.expectEqualSlices(
            u8,
            std.mem.sliceAsBytes(serial.physics.manifolds.items.items),
            std.mem.sliceAsBytes(parallel.physics.manifolds.items.items),
        );
        try testing.expectEqual(a.awake, b.awake);
        try testing.expectEqual(a.max_penetration, b.max_penetration);
        try testing.expectEqual(a.impact_sites, b.impact_sites);
        try testing.expectEqual(a.impact_voxels, b.impact_voxels);
        try testing.expectEqual(a.impacts_dropped, b.impacts_dropped);
        try testing.expectEqual(a.debris_created, b.debris_created);
        try testing.expectEqual(a.debris_dropped, b.debris_dropped);
        try testing.expectEqual(a.bodies_settled, b.bodies_settled);
        try testing.expectEqual(a.bodies_merged, b.bodies_merged);
        try testing.expectEqual(a.merges_deferred, b.merges_deferred);
        try testing.expectEqual(a.bvh_nodes, b.bvh_nodes);
        try testing.expectEqual(a.bvh_depth, b.bvh_depth);
        try testing.expectEqualSlices(
            u8,
            std.mem.sliceAsBytes(serial.physics.bvh.nodes.items),
            std.mem.sliceAsBytes(parallel.physics.bvh.nodes.items),
        );
        try testing.expectEqualSlices(u32, serial.physics.bvh.order.items, parallel.physics.bvh.order.items);
    }

    try testing.expectEqual(serial.physics.bodies.count(), parallel.physics.bodies.count());
    var it = serial.physics.bodies.iterator();
    while (it.next()) |e| {
        const other = parallel.get(e.id).?;
        try testing.expectEqual(e.ptr.pos, other.pos);
        try testing.expectEqual(e.ptr.rot, other.rot);
        try testing.expectEqual(e.ptr.vel, other.vel);
        try testing.expectEqual(e.ptr.omega, other.omega);
    }
}

test "one worker and sixteen build the same tree, byte for byte" {
    var io_a: std.Io.Threaded = .init(testing.allocator, .{});
    defer io_a.deinit();
    var io_b: std.Io.Threaded = .init(testing.allocator, .{});
    defer io_b.deinit();

    var one = try World.init(testing.allocator);
    defer one.deinit();
    try one.useThreads(io_a.io(), 1);
    try World.testAddPile(&one, 4);

    var many = try World.init(testing.allocator);
    defer many.deinit();
    try many.useThreads(io_b.io(), 16);
    try World.testAddPile(&many, 4);

    for (0..30) |_| {
        _ = try one.step();
        _ = try many.step();
    }

    try testing.expect(one.physics.bvh.nodeCount() > 1);
    try testing.expectEqualSlices(
        u8,
        std.mem.sliceAsBytes(one.physics.bvh.nodes.items),
        std.mem.sliceAsBytes(many.physics.bvh.nodes.items),
    );
    try testing.expectEqualSlices(u32, one.physics.bvh.order.items, many.physics.bvh.order.items);
}

test "one worker and sixteen reduce to the same manifolds" {
    var io_a: std.Io.Threaded = .init(testing.allocator, .{});
    defer io_a.deinit();
    var io_b: std.Io.Threaded = .init(testing.allocator, .{});
    defer io_b.deinit();

    var one = try World.init(testing.allocator);
    defer one.deinit();
    try one.useThreads(io_a.io(), 1);
    try World.testAddPile(&one, 4);

    var many = try World.init(testing.allocator);
    defer many.deinit();
    try many.useThreads(io_b.io(), 16);
    try World.testAddPile(&many, 4);

    var solved: u32 = 0;
    for (0..40) |_| {
        const a = try one.step();
        const b = try many.step();
        solved += a.contacts;
        try testing.expectEqual(a.contacts, b.contacts);
        try testing.expectEqual(a.manifolds, b.manifolds);
        try testing.expectEqual(a.warm_started, b.warm_started);
        try testing.expectEqualSlices(
            u8,
            std.mem.sliceAsBytes(one.physics.manifolds.items.items),
            std.mem.sliceAsBytes(many.physics.manifolds.items.items),
        );
        try testing.expectEqualSlices(
            u8,
            std.mem.sliceAsBytes(one.physics.manifolds.points.slice().items(.id)),
            std.mem.sliceAsBytes(many.physics.manifolds.points.slice().items(.id)),
        );
    }
    try testing.expect(solved > 0);
}

test "a raycast finds the same thing whether the frame was threaded" {
    var serial = try World.init(testing.allocator);
    defer serial.deinit();
    try World.testAddPile(&serial, 3);

    var threaded_io: std.Io.Threaded = .init(testing.allocator, .{});
    defer threaded_io.deinit();

    var parallel = try World.init(testing.allocator);
    defer parallel.deinit();
    try parallel.useThreads(threaded_io.io(), 4);
    try World.testAddPile(&parallel, 3);

    for (0..40) |_| {
        _ = try serial.step();
        _ = try parallel.step();
    }

    const ray: query.Ray = .{ .origin = Vec3.init(0.35, 20, 0.35), .dir = Vec3.init(0, -1, 0) };
    var a: [16]query.Hit = undefined;
    var b: [16]query.Hit = undefined;
    const from_serial = serial.raycastAll(ray, .{}, &a);
    const from_parallel = parallel.raycastAll(ray, .{}, &b);

    try testing.expect(from_serial.items.len > 0);
    try testing.expectEqual(from_serial.items.len, from_parallel.items.len);
    try testing.expectEqual(from_serial.dropped, from_parallel.dropped);
    for (from_serial.items, from_parallel.items) |x, y| {
        try testing.expectEqualSlices(u8, std.mem.asBytes(&x), std.mem.asBytes(&y));
    }
}
