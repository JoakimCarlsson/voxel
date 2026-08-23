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
//!   4. solve      substepped contact solve, then sleep bookkeeping
//!   5. capture    store impulses for the next frame's warm start
//!
//! Phases are separate functions with no interleaving, which keeps the frame
//! deterministic: the same inputs produce the same outputs.
//!
//! # Handles
//!
//! Collapse creates and destroys bodies inside phase 1, so a `*Body` obtained
//! before `step` may dangle after it. Hold `Body.Id` across a step and re-resolve
//! with `get`.
//!
//! # Allocation
//!
//! `init` reserves every frame-loop budget from `config.budget`. `step` still
//! returns an error union because collapse allocates when it creates a fragment
//! or labels a body; the solver and contact generation do not allocate.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("config.zig");
const connectivity = @import("voxel/connectivity.zig");
const contacts = @import("physics/contacts.zig");
const edit = @import("voxel/edit.zig");
const math = @import("math.zig");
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
frame: u64 = 0,
last: Stats = .{},

/// Scratch list of dirty body handles, snapshotted at the start of the collapse
/// phase. Reused every frame so the phase does not allocate.
dirty: std.ArrayList(Body.Id) = .empty,

/// Create an empty world with every frame-loop budget reserved.
///
/// Errors: `error.OutOfMemory`.
pub fn init(gpa: std.mem.Allocator) !World {
    var w: World = .{
        .gpa = gpa,
        .bodies = try Body.Map.initCapacity(gpa, config.budget.bodies),
    };
    // Preallocate every frame-loop budget here, so the frame loop itself never
    // allocates and never has to report OutOfMemory.
    errdefer w.deinit();
    try w.contact_list.ensureTotalCapacity(gpa, config.budget.contacts);
    try w.dirty.ensureTotalCapacity(gpa, config.budget.bodies);
    try w.pool.addCapacity(gpa, config.budget.chunks);
    return w;
}

pub fn deinit(self: *World) void {
    var it = self.bodies.iterator();
    while (it.next()) |e| e.ptr.deinit(self.gpa);
    self.bodies.deinit(self.gpa);
    self.contact_list.deinit(self.gpa);
    self.cache.deinit(self.gpa);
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
        // Cheap sphere/AABB reject before touching voxels.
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
/// nothing moves or accelerates at the moment of the split.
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
        // Every voxel is gone. The body is finished.
        self.removeBody(id);
        return;
    }

    if (labeling.components.items.len == 1) {
        // Still one piece. If it lost its last anchor, the whole thing topples
        // rather than hanging in the air.
        if (!labeling.components.items[0].anchored and body.kind == .static) {
            body.kind = .dynamic;
            body.dirty = true;
            body.wake();
            stats.splits += 1;
        }
        return;
    }

    stats.splits += 1;

    // Whatever stays behind: the largest anchored piece, or if nothing is
    // anchored the largest piece, so the biggest chunk keeps the identity.
    const keep = labeling.largestAnchored() orelse largest(&labeling);

    for (labeling.components.items, 0..) |*comp, i| {
        if (i == keep) continue;

        if (comp.size() < config.min_fragment_voxels) {
            // Dust. Simulating it would mean hundreds of one-voxel bodies that
            // never sleep, so it is removed instead.
            for (comp.voxels.items) |v| _ = body.grid.clear(v);
            stats.dust_voxels += comp.size();
            body.dirty = true;
            continue;
        }

        if (self.dynamicCount() >= config.budget.fragments) {
            // Budget full. The voxels stay attached to the parent rather than
            // vanishing: visually wrong is better than silently deleting the
            // world, and the count says it happened.
            stats.fragments_dropped += 1;
            continue;
        }

        const frag_id = try self.addBody(.dynamic);
        const frag = self.bodies.get(frag_id).?;
        // Inherit the parent's frame exactly, so the voxel coordinates keep
        // their meaning and nothing has to be rebased.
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
        // The fragment leaves with the velocity the parent had at that point.
        frag.vel = parent.velocityAt(frag.pos);
        frag.omega = parent.omega;
        frag.wake();
        // Go through `refresh` rather than rebuilding pieces by hand: it is the
        // one place that populates *all* the derived data, including the bounds
        // cache. Doing it manually here left every fragment without a cached
        // bounds, so the raymarcher fell back to a full grid scan per ray.
        frag.dirty = true;
        try frag.refresh(self.gpa);

        parent.dirty = true;
        stats.fragments_created += 1;
    }

    if (self.bodies.get(id)) |b| {
        if (b.grid.isEmpty()) self.removeBody(id);
    }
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
/// Errors: `error.OutOfMemory` from collapse or refresh.
pub fn step(self: *World) !Stats {
    const zone = profile.begin(.simulate);
    defer zone.end();

    var stats: Stats = .{ .frame = self.frame };

    // Phase 2: collapse. Snapshot the dirty set first, because splitting adds
    // bodies and we must not relabel a fragment in the same frame it was born.
    self.dirty.clearRetainingCapacity();
    {
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            if (e.ptr.dirty) try self.dirty.append(self.gpa, e.id);
        }
    }
    for (self.dirty.items) |id| try self.collapse(id, &stats);

    // Phase 3: refresh derived data.
    {
        const refresh_zone = profile.begin(.refresh);
        defer refresh_zone.end();
        var it = self.bodies.iterator();
        while (it.next()) |e| try e.ptr.refresh(self.gpa);
    }

    // Phase 4: contacts.
    const cstats = try contacts.generate(&self.bodies, &self.contact_list, &self.cache, self.gpa);
    stats.contacts = cstats.generated;
    stats.contacts_dropped = cstats.dropped;
    stats.warm_started = cstats.warm_started;

    // Phase 5: solve.
    const sstats = solver.step(&self.bodies, &self.contact_list, config.dt);
    stats.awake = sstats.awake;
    stats.asleep = sstats.asleep;
    stats.max_penetration = sstats.max_penetration;

    // Phase 6: remember impulses for next frame.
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

    // Sever it at y == 10 by carving straight through.
    const body = w.get(id).?;
    const cut_at = body.voxelCenterWorld(IVec3.init(2, 10, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);

    const before_bodies = w.bodies.count();
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 1), stats.splits);
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
    try testing.expectEqual(before_bodies + 1, w.bodies.count());

    // The original still exists, is still static, and is the bottom half.
    const base = w.get(id).?;
    try testing.expectEqual(Body.Kind.static, base.kind);
    try testing.expect(base.grid.isSolid(IVec3.init(0, 0, 0)));
    try testing.expect(!base.grid.isSolid(IVec3.init(0, 19, 0)));

    // The fragment is dynamic and holds the top.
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

    // A static slab with no anchor at all: nothing holds it up.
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
        // An anchored block, plus two lone voxels floating away from it.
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
    // The anchored block is untouched.
    try testing.expect(w.get(id).?.grid.isSolid(IVec3.init(0, 0, 0)));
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

    // Everything is accounted for: still attached, carved away, or dust.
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

    // Where a voxel in the future fragment sits before the split.
    const probe = IVec3.init(1, 18, 1);
    const before = w.get(id).?.voxelCenterWorld(probe);

    const cut_at = w.get(id).?.voxelCenterWorld(IVec3.init(2, 10, 2));
    _ = w.carveSphere(cut_at, 4.0 * config.voxel_size);

    // Collapse only, no integration, so any movement is the split's fault.
    var stats: Stats = .{};
    self_collapse: {
        var dirty_ids: std.ArrayList(Body.Id) = .empty;
        defer dirty_ids.deinit(w.gpa);
        var it = w.bodies.iterator();
        while (it.next()) |e| {
            if (e.ptr.dirty) try dirty_ids.append(w.gpa, e.id);
        }
        for (dirty_ids.items) |i| try w.collapse(i, &stats);
        break :self_collapse;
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
