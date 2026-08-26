//! Owns the bodies and runs the simulation.
//!
//! `World` holds the body registry, the chunk pool every body draws from, the
//! frame's contact list and the warm-start cache. Callers edit voxels (directly
//! or via `carveSphere`), then call `step` once per fixed timestep.
//!
//! # Frame order
//!
//! `step` runs these phases in sequence:
//!
//!   1. collapse   relabel every dirty body, split off unsupported components
//!   2. refresh    rebuild derived data for dirty bodies
//!   3. contacts   broadphase and narrowphase
//!   4. islands    partition the contacts into independent groups
//!   5. solve      substepped contact solve, then sleep bookkeeping
//!   6. capture    store impulses for the next frame's warm start
//!
//! Phases are separate functions with no interleaving, which keeps the frame
//! deterministic: the same inputs produce the same outputs.
//!
//! # Threads
//!
//! `useThreads` fans the contact and solve phases out across worker tasks,
//! barriered at the phase boundary: contacts partitioned by first body, the
//! solve by island, both merged in a fixed order. A threaded frame produces the
//! numbers a single-threaded one produces, bit for bit. Every other phase runs
//! on the calling thread.
//!
//! # Handles
//!
//! Collapse creates and destroys bodies inside phase 1, so a `*Body` obtained
//! before `step` may dangle after it. Hold `Body.Id` across a step and re-resolve
//! with `get`.
//!
//! A `World` holding a body must not be copied or moved: every body's grid
//! points into `pool`. Build one in place and pass it by pointer.
//!
//! # Allocation
//!
//! `init` reserves every frame-loop budget from `config.budget`. `step` still
//! returns an error union because collapse allocates when it creates a fragment
//! or labels a body; the solver and contact generation do not allocate.
//!
//! Thread safety: a `World` is owned by one thread. `step` may hand parts of a
//! phase to workers, and joins them before it returns.
const std = @import("std");
const config = @import("core/config.zig");
const connectivity = @import("voxel/connectivity.zig");
const contacts = @import("physics/contacts.zig");
const edit = @import("voxel/edit.zig");
const islands = @import("physics/islands.zig");
const math = @import("core/math.zig");
const profile = @import("core/profile.zig");
const solver = @import("physics/solver.zig");
const Body = @import("voxel/Body.zig");
const Chunk = @import("voxel/Chunk.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

const World = @This();

/// What happened during one `step`.
pub const Stats = struct {
    /// Frame index this describes.
    frame: u64 = 0,
    /// Live bodies after the step.
    bodies: u32 = 0,
    /// Of those, how many are dynamic.
    dynamic: u32 = 0,
    /// Dynamic bodies still simulating.
    awake: u32 = 0,
    /// Dynamic bodies asleep.
    asleep: u32 = 0,
    /// Contacts solved.
    contacts: u32 = 0,
    /// Contacts discarded for exceeding `config.budget.contacts`.
    contacts_dropped: u32 = 0,
    /// Contacts that inherited an impulse from the previous frame. A low ratio
    /// on a settled scene means the contact set is unstable.
    warm_started: u32 = 0,
    /// Deepest penetration observed during the solve, in metres.
    max_penetration: f32 = 0,
    /// Bodies that came apart, including a static body promoted to dynamic.
    splits: u32 = 0,
    /// New dynamic bodies created by collapse.
    fragments_created: u32 = 0,
    /// Components that would have become bodies but were refused because
    /// `config.budget.fragments` was reached. Their voxels stay attached to the
    /// parent.
    fragments_dropped: u32 = 0,
    /// Voxels deleted because their component was smaller than
    /// `config.min_fragment_voxels`.
    dust_voxels: u32 = 0,
};

gpa: std.mem.Allocator,
pool: Chunk.Pool = .empty,
bodies: Body.Map,
contact_list: contacts.List = .empty,
cache: contacts.Cache = .{},
island_set: islands.Set = .empty,
frame: u64 = 0,
last: Stats = .{},

/// How the parallel phases fan out, or null to run every phase on the calling
/// thread. Set by `useThreads`.
threads: ?Threads = null,

/// Scratch list of dirty body handles, snapshotted at the start of the collapse
/// phase. Reused every frame so the phase does not allocate.
dirty: std.ArrayList(Body.Id) = .empty,

/// Worker configuration for the phases that fan out.
pub const Threads = struct {
    /// Task runner. `std.Io.Threaded` gives real threads.
    io: std.Io,
    /// Tasks per parallel phase, in [1, `config.max_workers`].
    workers: u32,
    /// Per-worker contact scratch, `workers` long. Each holds its share of
    /// `config.budget.contacts`, so the parts together never exceed it.
    parts: []contacts.List,
};

/// Workers to ask `useThreads` for, given a requested count.
///
///   requested: worker tasks, or 0 for one per logical CPU
///
/// Clamped to [1, `config.max_workers`], and 1 where the CPU count cannot be
/// read.
pub fn workerCount(requested: u32) u32 {
    if (requested > 0) return @min(requested, config.max_workers);
    const cpus = std.Thread.getCpuCount() catch return 1;
    return @min(@as(u32, @intCast(cpus)), config.max_workers);
}

/// Create an empty world with every frame-loop budget reserved.
///
/// Errors: `error.OutOfMemory`.
pub fn init(gpa: std.mem.Allocator) !World {
    var w: World = .{
        .gpa = gpa,
        .bodies = try Body.Map.initCapacity(gpa, config.budget.bodies),
    };
    errdefer w.deinit();
    try w.contact_list.ensureTotalCapacity(gpa, config.budget.contacts);
    try w.dirty.ensureTotalCapacity(gpa, config.budget.bodies);
    try w.island_set.reserve(gpa);
    try w.pool.addCapacity(gpa, config.budget.chunks);
    return w;
}

/// Run the contact and solve phases across `workers` tasks.
///
///   io:      task runner; the calling thread takes one share of each phase
///   workers: tasks per parallel phase, clamped to [1, `config.max_workers`]
///
/// Reserves each worker's share of the contact budget, so the frame loop still
/// does not allocate, and leaves every result unchanged.
///
/// Call before the first `step`. Calling it again replaces the configuration.
///
/// Errors: `error.OutOfMemory`.
pub fn useThreads(self: *World, io: std.Io, workers: u32) !void {
    self.releaseThreads();
    const n = @min(@max(workers, 1), config.max_workers);
    const parts = try self.gpa.alloc(contacts.List, n);
    errdefer self.gpa.free(parts);
    @memset(parts, .empty);
    for (parts) |*part| try part.ensureTotalCapacity(self.gpa, config.budget.contacts / n);
    self.threads = .{ .io = io, .workers = n, .parts = parts };
}

fn releaseThreads(self: *World) void {
    const t = self.threads orelse return;
    for (t.parts) |*part| part.deinit(self.gpa);
    self.gpa.free(t.parts);
    self.threads = null;
}

pub fn deinit(self: *World) void {
    var it = self.bodies.iterator();
    while (it.next()) |e| e.ptr.deinit(self.gpa);
    self.bodies.deinit(self.gpa);
    self.releaseThreads();
    self.contact_list.deinit(self.gpa);
    self.cache.deinit(self.gpa);
    self.island_set.deinit(self.gpa);
    self.dirty.deinit(self.gpa);
    self.pool.deinit(self.gpa);
    self.* = undefined;
}

/// Create an empty body of the given kind and return its handle.
///
/// The body has no voxels; fill it via `edit`, then `refresh` or `step`.
///
/// Errors: `error.OutOfMemory`.
pub fn addBody(self: *World, kind: Body.Kind) !Body.Id {
    const body = Body.init(&self.pool, kind);
    return try self.bodies.add(self.gpa, body);
}

/// Resolve a handle, or null if the body is gone.
///
/// The pointer is valid until the next `step` or `addBody`.
pub fn get(self: *World, id: Body.Id) ?*Body {
    return self.bodies.get(id);
}

/// Destroy a body and return its chunks to the pool. No-op for a stale handle.
pub fn removeBody(self: *World, id: Body.Id) void {
    if (self.bodies.remove(self.gpa, id)) |taken| {
        var b = taken;
        b.deinit(self.gpa);
    }
}

/// Number of dynamic bodies. O(bodies).
pub fn dynamicCount(self: *World) u32 {
    var n: u32 = 0;
    var it = self.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind == .dynamic) n += 1;
    }
    return n;
}

// -- destruction -------------------------------------------------------------

/// Carve a world-space sphere out of every body it overlaps.
///
///   center: sphere centre in world metres
///   radius: sphere radius in metres
///
/// Returns the total voxels removed. Wakes every body it touches and marks it
/// dirty, so the next `step` relabels it. Never allocates.
///
/// Rejects bodies by bounding box first, so carving in empty space is cheap.
pub fn carveSphere(self: *World, center: Vec3, radius: f32) u32 {
    var removed: u32 = 0;
    defer profile.count(.carved_voxels, removed);
    var it = self.bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        const box = body.worldAabb() orelse continue;
        const closest = Vec3.init(
            std.math.clamp(center.x, box.min.x, box.max.x),
            std.math.clamp(center.y, box.min.y, box.max.y),
            std.math.clamp(center.z, box.min.z, box.max.z),
        );
        if (closest.sub(center).lenSq() > radius * radius) continue;

        const res = edit.carveSphere(body, center, radius);
        if (res.removed > 0) {
            removed += res.removed;
            body.wake();
        }
    }
    return removed;
}

// -- collapse ----------------------------------------------------------------

/// Relabel one body's components and split off those that are unsupported.
///
/// Outcomes, in order of precedence:
///   - no components: the body is destroyed.
///   - one component, unanchored, static: promoted to dynamic in place.
///   - one component otherwise: nothing happens.
///   - several components: the largest anchored one (or simply the largest, if
///     none is anchored) keeps the body and its handle; each other becomes a
///     new dynamic body, is deleted as dust, or is refused for budget.
///
/// A new fragment inherits the parent's orientation and voxel coordinates, and
/// its velocity is the parent's velocity at the fragment's centre of mass, so
/// nothing moves or accelerates at the moment of the split. It is refreshed
/// before this returns, so it leaves with every derived field populated,
/// including the bounds cache.
///
/// Errors: `error.OutOfMemory`.
///
/// Complexity: O(solid voxels of the body).
fn collapse(self: *World, id: Body.Id, stats: *Stats) !void {
    const zone = profile.begin(.collapse);
    defer zone.end();

    const body = self.bodies.get(id) orelse return;

    var labeling = try connectivity.label(
        self.gpa,
        &body.grid,
        connectivity.BelowHeight{ .y = body.anchor_below },
    );
    defer labeling.deinit(self.gpa);

    if (labeling.components.items.len == 0) {
        self.removeBody(id);
        return;
    }

    if (labeling.components.items.len == 1) {
        if (!labeling.components.items[0].anchored and body.kind == .static) {
            body.kind = .dynamic;
            body.dirty = true;
            body.wake();
            stats.splits += 1;
        }
        return;
    }

    stats.splits += 1;

    const keep = labeling.largestAnchored() orelse largest(&labeling);

    for (labeling.components.items, 0..) |*comp, i| {
        if (i == keep) continue;

        if (comp.size() < dustThreshold(body, comp)) {
            for (comp.voxels.items) |v| _ = body.grid.clear(v);
            stats.dust_voxels += comp.size();
            body.dirty = true;
            continue;
        }

        if (self.dynamicCount() >= config.budget.fragments) {
            stats.fragments_dropped += 1;
            continue;
        }

        const frag_id = try self.addBody(.dynamic);
        const frag = self.bodies.get(frag_id).?;
        const parent = self.bodies.get(id).?;
        frag.pos = parent.pos;
        frag.rot = parent.rot;
        frag.com = parent.com;

        for (comp.voxels.items) |v| {
            const mat = parent.grid.at(v);
            _ = try frag.grid.set(self.gpa, v, mat);
            _ = parent.grid.clear(v);
        }

        frag.recomputeMass();
        frag.vel = parent.velocityAt(frag.pos);
        frag.omega = parent.omega;
        frag.wake();
        frag.dirty = true;
        try frag.refresh(self.gpa);

        parent.dirty = true;
        stats.fragments_created += 1;
    }

    if (self.bodies.get(id)) |b| {
        if (b.grid.isEmpty()) self.removeBody(id);
    }
}

/// Voxel count below which `comp` is dust rather than a fragment.
///
/// A component may mix materials, and the threshold is the smallest of those
/// present, so a component holding any wood survives at wood's threshold. The
/// materials are only inspected when the component is small enough for the
/// answer to matter, so a large fragment costs one comparison.
fn dustThreshold(body: *const Body, comp: *const connectivity.Component) u32 {
    if (comp.size() >= material.fracture.max_dust_threshold) return material.fracture.max_dust_threshold;
    var least: u32 = material.fracture.max_dust_threshold;
    for (comp.voxels.items) |v| least = @min(least, material.fracture.dustThreshold(body.grid.at(v)));
    return least;
}

/// Index of the component with the most voxels. Asserts there is at least one.
fn largest(labeling: *const connectivity.Labeling) usize {
    var best: usize = 0;
    for (labeling.components.items, 0..) |c, i| {
        if (c.voxels.items.len > labeling.components.items[best].voxels.items.len) best = i;
    }
    return best;
}

// -- frame -------------------------------------------------------------------

/// Advance the world by `config.dt`.
///
/// Runs the phases described at the top of this file and returns what happened.
/// Bodies created by collapse are not relabelled again until the following
/// frame.
///
/// Errors: `error.OutOfMemory` from collapse, refresh, or an island partition
/// larger than the reserved budgets.
pub fn step(self: *World) !Stats {
    const zone = profile.begin(.simulate);
    defer zone.end();

    var stats: Stats = .{ .frame = self.frame };

    self.dirty.clearRetainingCapacity();
    {
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            if (e.ptr.dirty) try self.dirty.append(self.gpa, e.id);
        }
    }
    for (self.dirty.items) |id| try self.collapse(id, &stats);

    {
        const refresh_zone = profile.begin(.refresh);
        defer refresh_zone.end();
        var it = self.bodies.iterator();
        while (it.next()) |e| try e.ptr.refresh(self.gpa);
    }

    const cstats = if (self.threads) |t|
        try contacts.generateParallel(&self.bodies, &self.contact_list, &self.cache, self.gpa, t.io, t.parts)
    else
        try contacts.generate(&self.bodies, &self.contact_list, &self.cache, self.gpa);
    stats.contacts = cstats.generated;
    stats.contacts_dropped = cstats.dropped;
    stats.warm_started = cstats.warm_started;

    try islands.build(&self.island_set, self.gpa, &self.bodies, &self.contact_list);

    const sstats = if (self.threads) |t|
        solver.stepThreaded(&self.bodies, &self.contact_list, &self.island_set, config.dt, t.io, t.workers)
    else
        solver.step(&self.bodies, &self.contact_list, &self.island_set, config.dt);
    stats.awake = sstats.awake;
    stats.asleep = sstats.asleep;
    stats.max_penetration = sstats.max_penetration;

    try self.cache.capture(self.gpa, &self.contact_list);

    stats.bodies = self.bodies.count();
    stats.dynamic = self.dynamicCount();

    profile.count(.frames, 1);
    profile.count(.bodies, stats.bodies);
    profile.count(.bodies_dynamic, stats.dynamic);
    profile.count(.bodies_awake, stats.awake);
    profile.count(.contacts, stats.contacts);
    profile.count(.contacts_dropped, stats.contacts_dropped);
    profile.count(.contacts_warm_started, stats.warm_started);
    profile.count(.splits, stats.splits);
    profile.count(.fragments, stats.fragments_created);
    profile.count(.dust_voxels, stats.dust_voxels);

    self.frame += 1;
    self.last = stats;
    return stats;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("voxel/material.zig");

test "world init preallocates its budgets" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    try testing.expect(w.contact_list.capacity >= config.budget.contacts);
    try testing.expect(w.dirty.capacity >= config.budget.bodies);
    try testing.expectEqual(@as(u32, 0), w.bodies.count());
}

test "cutting a column in half drops the top as a new dynamic body" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(w.gpa);
    }

    const body = w.get(id).?;
    const cut_at = body.voxelCenterWorld(IVec3.init(2, 10, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);

    const before_bodies = w.bodies.count();
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 1), stats.splits);
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
    try testing.expectEqual(before_bodies + 1, w.bodies.count());

    const base = w.get(id).?;
    try testing.expectEqual(Body.Kind.static, base.kind);
    try testing.expect(base.grid.isSolid(IVec3.init(0, 0, 0)));
    try testing.expect(!base.grid.isSolid(IVec3.init(0, 19, 0)));

    var found: ?*Body = null;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind == .dynamic) found = e.ptr;
    }
    try testing.expect(found != null);
    try testing.expect(found.?.grid.isSolid(IVec3.init(0, 19, 0)));
    try testing.expect(found.?.inv_mass > 0);
}

test "the severed top actually falls" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(w.gpa);
    }
    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(2, 12, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);
    _ = try w.step();

    var frag: Body.Id = .none;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind == .dynamic) frag = e.id;
    }
    try testing.expect(!frag.isNone());
    const start_y = w.get(frag).?.pos.y;

    for (0..60) |_| _ = try w.step();

    const end_y = w.get(frag).?.pos.y;
    try testing.expect(end_y < start_y - 0.1);
}

test "an unanchored body topples as a whole instead of hanging" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 30, 0), IVec3.init(5, 33, 5), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = true;
    }

    _ = try w.step();
    try testing.expectEqual(Body.Kind.dynamic, w.get(id).?.kind);
    try testing.expect(w.get(id).?.inv_mass > 0);
}

test "tiny fragments become dust instead of bodies" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), material.concrete);
        _ = try body.grid.set(w.gpa, IVec3.init(20, 20, 20), material.concrete);
        _ = try body.grid.set(w.gpa, IVec3.init(25, 25, 25), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = true;
    }

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 2), stats.dust_voxels);
    try testing.expectEqual(@as(u32, 0), stats.fragments_created);
    try testing.expect(!w.get(id).?.grid.isSolid(IVec3.init(20, 20, 20)));
    try testing.expect(w.get(id).?.grid.isSolid(IVec3.init(0, 0, 0)));
}

test "a material with a lower dust threshold survives where concrete does not" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(5, 5, 5), material.concrete);
        _ = try edit.fillBox(w.gpa, body, IVec3.init(20, 20, 20), IVec3.init(21, 20, 20), material.concrete);
        _ = try edit.fillBox(w.gpa, body, IVec3.init(30, 30, 30), IVec3.init(31, 30, 30), material.wood);
        try body.refresh(w.gpa);
        body.dirty = true;
    }

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 2), stats.dust_voxels);
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
    try testing.expect(!w.get(id).?.grid.isSolid(IVec3.init(20, 20, 20)));
    try testing.expect(!w.get(id).?.grid.isSolid(IVec3.init(30, 30, 30)));
}

test "a body carved to nothing is removed" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(2, 2, 2), material.concrete);
        try body.refresh(w.gpa);
    }

    _ = w.carveSphere(w.get(id).?.voxelCenterWorld(IVec3.init(1, 1, 1)), 1.0);
    _ = try w.step();

    try testing.expect(w.get(id) == null);
    try testing.expectEqual(@as(u32, 0), w.bodies.count());
}

test "splitting preserves total voxel count" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(5, 25, 5), material.concrete);
        try body.refresh(w.gpa);
    }

    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(3, 13, 3));
    const carved = w.carveSphere(cut_at, 5.0 * config.voxel_size);
    const before: u64 = 6 * 26 * 6;

    const stats = try w.step();

    var total: u64 = 0;
    var it = w.bodies.iterator();
    while (it.next()) |e| total += e.ptr.grid.solid;

    try testing.expectEqual(before, total + carved + stats.dust_voxels);
}

test "fragments keep their world position across the split" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        body.anchor_below = 0;
        body.pos = Vec3.init(4, 1, -2);
        body.rot = math.Quat.fromAxisAngle(Vec3.init(0.2, 1, 0.1), 0.6);
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(3, 19, 3), material.concrete);
        try body.refresh(w.gpa);
    }

    const probe = IVec3.init(1, 18, 1);
    const before = w.get(id).?.voxelCenterWorld(probe);

    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(2, 10, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);

    var stats: Stats = .{};
    {
        var dirty_ids: std.ArrayList(Body.Id) = .empty;
        defer dirty_ids.deinit(w.gpa);
        var it = w.bodies.iterator();
        while (it.next()) |e| {
            if (e.ptr.dirty) try dirty_ids.append(w.gpa, e.id);
        }
        for (dirty_ids.items) |i| try w.collapse(i, &stats);
    }
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);

    var frag: ?*Body = null;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind == .dynamic) frag = e.ptr;
    }
    const after = frag.?.voxelCenterWorld(probe);
    try testing.expect(before.eqlApprox(after, 1e-4));
}

/// Fill `w` with a static floor and two layers of loose blocks above it.
fn addPile(w: *World, blocks: i32) !void {
    const floor = try w.addBody(.static);
    {
        const body = w.get(floor).?;
        body.anchor_below = 1;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(-4, 0, -4), IVec3.init(20, 1, 20), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = false;
    }

    var layer: i32 = 0;
    while (layer < 2) : (layer += 1) {
        var i: i32 = 0;
        while (i < blocks) : (i += 1) {
            var j: i32 = 0;
            while (j < blocks) : (j += 1) {
                const id = try w.addBody(.dynamic);
                const body = w.get(id).?;
                _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.init(2, 2, 2), material.concrete);
                try body.refresh(w.gpa);
                body.pos = Vec3.init(
                    @as(f32, @floatFromInt(i)) * 0.45 + 1.0,
                    @as(f32, @floatFromInt(layer)) * 0.6 + 0.6,
                    @as(f32, @floatFromInt(j)) * 0.45 + 1.0,
                );
                body.dirty = false;
            }
        }
    }
}

test "a pile splits into one island per stack" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    try addPile(&w, 3);

    for (0..30) |_| _ = try w.step();

    try testing.expect(w.island_set.count() > 1);
    var members: usize = 0;
    for (0..w.island_set.count()) |i| members += w.island_set.membersOf(i).len;
    try testing.expectEqual(@as(usize, w.dynamicCount()), members);
    try testing.expect(w.island_set.largest() < w.last.contacts);
}

test "threading the frame changes no result" {
    var serial = try World.init(testing.allocator);
    defer serial.deinit();
    try addPile(&serial, 3);

    var threaded_io: std.Io.Threaded = .init(testing.allocator, .{});
    defer threaded_io.deinit();

    var parallel = try World.init(testing.allocator);
    defer parallel.deinit();
    try parallel.useThreads(threaded_io.io(), 4);
    try addPile(&parallel, 3);

    for (0..40) |_| {
        const a = try serial.step();
        const b = try parallel.step();
        try testing.expectEqual(a.contacts, b.contacts);
        try testing.expectEqual(a.warm_started, b.warm_started);
        try testing.expectEqual(a.awake, b.awake);
        try testing.expectEqual(a.max_penetration, b.max_penetration);
    }

    try testing.expectEqual(serial.bodies.count(), parallel.bodies.count());
    var it = serial.bodies.iterator();
    while (it.next()) |e| {
        const other = parallel.get(e.id).?;
        try testing.expectEqual(e.ptr.pos, other.pos);
        try testing.expectEqual(e.ptr.rot, other.rot);
        try testing.expectEqual(e.ptr.vel, other.vel);
        try testing.expectEqual(e.ptr.omega, other.omega);
    }
}
