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
//!   7. debris     merge sleeping rubble, settle supported sleepers to static
//!
//! Debris runs last because both of its steps read what the solve decided --
//! which bodies are asleep -- and both destroy or convert bodies, which collapse
//! at the top of the frame must not see half-done.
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
const config = @import("config.zig");
const connectivity = @import("voxel/connectivity.zig");
const contacts = @import("physics/contacts.zig");
const edit = @import("voxel/edit.zig");
const islands = @import("physics/islands.zig");
const material = @import("voxel/material.zig");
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
    /// Dynamic bodies the debris phase converted back to static geometry.
    bodies_settled: u32 = 0,
    /// Bodies absorbed into a sleeping neighbour and destroyed.
    bodies_merged: u32 = 0,
    /// Merge groups left for a later frame because `config.max_merges_per_frame`
    /// was reached. A budget decision, not an error.
    merges_deferred: u32 = 0,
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

/// Per-slot support state for the debris phase, rebuilt each frame from the
/// contact list. Reused so the phase does not allocate.
support: std.ArrayList(Support) = .empty,
/// This frame's merge candidates, in slot order. Reused so the phase does not
/// allocate.
rubble: std.ArrayList(Rubble) = .empty,
/// Scratch for one body's voxels resampled into another body's lattice. Reused
/// so the phase does not allocate.
resampled: std.ArrayList(Voxel) = .empty,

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
    try w.support.ensureTotalCapacity(gpa, config.budget.bodies);
    try w.rubble.ensureTotalCapacity(gpa, config.budget.fragments);
    try w.resampled.ensureTotalCapacity(gpa, material.fracture.max_rubble_threshold);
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
    self.support.deinit(self.gpa);
    self.rubble.deinit(self.gpa);
    self.resampled.deinit(self.gpa);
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
///   - one component, unanchored, static, not settled: promoted to dynamic in
///     place. A body the debris phase settled is left alone, or it would be
///     promoted back the frame after it settled; `Body.wake` clears the flag, so
///     shooting settled debris returns it to this path.
///   - one component otherwise: nothing happens.
///   - several components: the largest anchored one (or simply the largest, if
///     none is anchored) keeps the body and its handle; each other becomes a
///     new dynamic body, is deleted as dust, or is refused for budget. A static
///     body whose kept component is unanchored is promoted here too, in the same
///     pass: `refresh` clears `dirty` before the next frame, so there is no
///     later relabel to do it.
///
/// Both promotions honour `Body.settled`: debris the debris phase put back into
/// static geometry stays there until something wakes it.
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
        if (!labeling.components.items[0].anchored and body.kind == .static and !body.settled) {
            body.kind = .dynamic;
            body.dirty = true;
            body.wake();
            stats.splits += 1;
        }
        return;
    }

    stats.splits += 1;

    const keep = labeling.largestAnchored() orelse largest(&labeling);
    const keep_anchored = labeling.components.items[keep].anchored;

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

    const kept = self.bodies.get(id) orelse return;
    if (kept.grid.isEmpty()) {
        self.removeBody(id);
        return;
    }
    if (kept.kind == .static and !keep_anchored and !kept.settled) {
        kept.kind = .dynamic;
        kept.wake();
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

// -- debris ------------------------------------------------------------------

/// One voxel resampled from one body's lattice into another's.
const Voxel = struct {
    coord: IVec3,
    mat: u8,
};

/// What the frame's contacts said about one body's support.
///
/// Recorded per slot rather than per handle so the pass is one walk of the
/// contact list with no lookup, and read back in slot order.
const Support = enum(u8) {
    /// Nothing held this body up this frame. A body with no support cannot
    /// settle, or one asleep in mid-air would freeze there.
    none,
    /// Every supporting contact so far was against static geometry or the
    /// ground plane.
    static_only,
    /// At least one supporting contact was against another dynamic body, which
    /// can still move, so this body must not settle.
    has_dynamic,
};

/// One merge candidate: a sleeping body small enough to be absorbed.
const Rubble = struct {
    id: Body.Id,
    /// World bounds, already grown by half the merge reach.
    box: Body.Aabb,
    voxels: u32,
    /// Union-find parent, an index into `World.rubble`. Its own index when it
    /// is a root.
    group: u32,
};

/// How close two rubble bodies must be to merge, in metres. One voxel, so
/// bodies resting against each other qualify and bodies merely near each other
/// do not.
const merge_reach: f32 = config.voxel_size;

/// Smallest upward component of a contact normal that counts as holding a body
/// up, dimensionless.
///
/// cos(60 degrees). A contact steeper than this is a wall the body leans on or
/// a neighbour pressing down on it, neither of which decides whether the ground
/// under it can move; only what is underneath does.
const support_normal_min: f32 = 0.5;

/// Refresh `Body.rests_on_static` for every awake dynamic body.
///
/// Contact generation skips a sleeping body, so this is the last frame in which
/// the answer exists: once a body sleeps it keeps the verdict it earned while
/// awake, and `Body.wake` is what invalidates it.
///
/// Only contacts that hold the body up are considered, per
/// `support_normal_min`. A block with a loose block sitting on top of it is
/// still resting on the ground, and would otherwise never settle -- which would
/// leave a stack stuck as a stack for ever.
///
/// Errors: `error.OutOfMemory` only when `support` needs to grow past the
/// reserved body budget.
///
/// Complexity: O(slots + contacts).
fn updateSupport(self: *World) !void {
    self.support.clearRetainingCapacity();
    try self.support.appendNTimes(self.gpa, .none, self.bodies.slotCount());

    const slice = self.contact_list.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    for (0..self.contact_list.len) |i| {
        if (normals[i].y <= support_normal_min) continue;
        const state = &self.support.items[a_ids[i].index];
        if (state.* == .has_dynamic) continue;
        const b = b_ids[i];
        const against_static = b.isNone() or if (self.bodies.get(b)) |body| body.kind == .static else true;
        state.* = if (against_static) .static_only else .has_dynamic;
    }

    for (self.support.items, 0..) |state, slot| {
        const body = self.bodies.atSlot(slot) orelse continue;
        if (body.kind != .dynamic or body.asleep) continue;
        body.rests_on_static = state == .static_only;
    }
}

/// Voxel count at or below which `body` may be absorbed into a neighbour.
///
/// A body may mix materials, and the threshold is the smallest of those
/// present, so a body holding any steel merges only at steel's threshold. The
/// materials are only inspected when the body is small enough for the answer to
/// matter, so a large body costs one comparison.
fn rubbleThreshold(body: *const Body) u32 {
    if (body.grid.solid > material.fracture.max_rubble_threshold) return 0;
    var least: u32 = material.fracture.max_rubble_threshold;
    var it = body.grid.solidIterator();
    while (it.next()) |item| least = @min(least, material.fracture.rubbleThreshold(item.mat));
    return least;
}

/// Collect this frame's merge candidates into `rubble`, in slot order.
///
/// Errors: `error.OutOfMemory` only when `rubble` needs to grow past the
/// reserved fragment budget.
fn collectRubble(self: *World) !void {
    self.rubble.clearRetainingCapacity();
    for (0..self.bodies.slotCount()) |slot| {
        const body = self.bodies.atSlot(slot) orelse continue;
        if (body.kind != .dynamic or !body.asleep) continue;
        if (body.grid.solid == 0) continue;
        if (body.grid.solid > rubbleThreshold(body)) continue;
        const box = body.worldAabb() orelse continue;
        try self.rubble.append(self.gpa, .{
            .id = self.bodies.idAt(slot),
            .box = box.expand(merge_reach * 0.5),
            .voxels = @intCast(body.grid.solid),
            .group = @intCast(self.rubble.items.len),
        });
    }
}

/// Union-find root of candidate `i`, with path compression.
fn groupRoot(rubble: []Rubble, i: u32) u32 {
    var root = i;
    while (rubble[root].group != root) root = rubble[root].group;
    var walk = i;
    while (rubble[walk].group != root) {
        const next = rubble[walk].group;
        rubble[walk].group = root;
        walk = next;
    }
    return root;
}

/// Union every pair of candidates whose grown bounds overlap.
///
/// The lower index becomes the root, so the grouping follows slot order and
/// nothing else.
///
/// Complexity: O(candidates^2).
fn groupRubble(rubble: []Rubble) void {
    for (0..rubble.len) |i| {
        for (i + 1..rubble.len) |j| {
            if (!rubble[i].box.overlaps(rubble[j].box)) continue;
            const a = groupRoot(rubble, @intCast(i));
            const b = groupRoot(rubble, @intCast(j));
            if (a == b) continue;
            rubble[@max(a, b)].group = @min(a, b);
        }
    }
}

/// Whether `coord` is face-adjacent to `target`'s grid, or to a voxel of
/// `placed` already reached, or duplicates one of those.
fn touchesReached(target: *const Body, placed: []const Voxel, reached: []const bool, coord: IVec3) bool {
    for (placed, 0..) |other, i| {
        if (reached[i] and other.coord.eql(coord)) return true;
    }
    for (Body.neighbours) |n| {
        const probe = coord.add(n);
        if (target.grid.isSolid(probe)) return true;
        for (placed, 0..) |other, i| {
            if (reached[i] and other.coord.eql(probe)) return true;
        }
    }
    return false;
}

/// Whether `placed` plus `target`'s existing voxels form one connected piece.
///
/// A flood fill over `placed` alone, seeded from the entries face-adjacent to
/// `target`'s grid: everything already in `target` is connected by
/// construction, so reaching every new voxel from there is the whole question.
///
/// Duplicate coordinates in `placed` count as one voxel, which is what makes a
/// resampling collision harmless here.
///
/// Complexity: O(placed^2 * 6), bounded by the largest rubble threshold in the
/// material table.
fn connectedToTarget(target: *const Body, placed: []const Voxel) bool {
    if (placed.len == 0) return true;

    var storage = [_]bool{false} ** material.fracture.max_rubble_threshold;
    if (placed.len > storage.len) return false;
    const reached = storage[0..placed.len];

    var found: usize = 0;
    var progress = true;
    while (progress) {
        progress = false;
        for (placed, 0..) |v, i| {
            if (reached[i]) continue;
            if (!touchesReached(target, placed, reached, v.coord)) continue;
            reached[i] = true;
            found += 1;
            progress = true;
        }
    }
    return found == placed.len;
}

/// Resample `source`'s voxels into `target`'s lattice, into `self.resampled`.
///
/// Returns false when the result would not be one connected piece with what
/// `target` already holds, which is when the two do not really touch. Merging a
/// disconnected pair produces a body `collapse` splits straight back apart on
/// the next frame -- a loop rather than a merge.
///
/// Resampling goes through `Body.worldToVoxel`, which floors, so the result is a
/// voxel-scale approximation of `source` rather than a copy of it. Where two of
/// `source`'s voxels land in one target voxel, or one lands on a voxel `target`
/// already holds, the material already in the target lattice wins.
///
/// Errors: `error.OutOfMemory` only when `resampled` needs to grow past the
/// largest rubble threshold in the material table.
///
/// Complexity: O(source voxels), plus the connectivity check.
fn resample(self: *World, target: *const Body, source: *const Body) !bool {
    self.resampled.clearRetainingCapacity();
    var it = source.grid.solidIterator();
    while (it.next()) |item| {
        const coord = target.worldToVoxel(source.voxelCenterWorld(item.coord));
        if (target.grid.isSolid(coord)) continue;
        try self.resampled.append(self.gpa, .{ .coord = coord, .mat = item.mat });
    }
    return connectedToTarget(target, self.resampled.items);
}

/// One input's contribution to a merge, sampled before it is destroyed.
const Momentum = struct {
    mass: f32,
    linear: Vec3,
    /// World-space angular momentum about this body's own centre of mass. Zero
    /// where the inertia tensor cannot be inverted, which is a body with no
    /// mass.
    spin: Vec3,
    /// World position of that centre of mass, in metres.
    pos: Vec3,

    fn of(body: *const Body) Momentum {
        const spin = if (body.invInertiaWorld().inverse()) |inertia|
            inertia.mulVec(body.omega)
        else
            Vec3.zero;
        return .{
            .mass = body.mass,
            .linear = body.vel.scale(body.mass),
            .spin = spin,
            .pos = body.pos,
        };
    }
};

/// Absorb every other member of group `root` into its largest member.
///
/// The largest member keeps the body and its handle, which is also what
/// minimises how much geometry is resampled. Ties go to the lowest slot, so the
/// choice comes from the data rather than from iteration order.
///
/// Momentum is conserved: the merged body takes the combined linear momentum
/// over its recomputed mass, and the combined angular momentum about its new
/// centre of mass. Every input is asleep, so both are zero in practice.
///
/// The merged body stays asleep, and rests on static geometry only if every
/// input did. Its settle timer restarts, because its geometry is no longer the
/// geometry that earned the time.
///
/// The absorbed bodies go through `removeBody`, so their handles stop resolving.
/// Nothing is woken: every voxel they held is still there, in the merged body's
/// lattice.
///
/// Errors: `error.OutOfMemory` from `resample` or from growing the merged grid.
fn mergeGroup(self: *World, root: u32, stats: *Stats) !void {
    var target_at: u32 = root;
    for (self.rubble.items, 0..) |c, i| {
        if (groupRoot(self.rubble.items, @intCast(i)) != root) continue;
        if (c.voxels > self.rubble.items[target_at].voxels) target_at = @intCast(i);
    }

    const target_id = self.rubble.items[target_at].id;
    const start = Momentum.of(self.bodies.get(target_id).?);
    var linear = start.linear;
    var spin = start.spin;
    var rests_on_static = self.bodies.get(target_id).?.rests_on_static;
    var absorbed: u32 = 0;

    for (self.rubble.items, 0..) |c, i| {
        if (i == target_at) continue;
        if (groupRoot(self.rubble.items, @intCast(i)) != root) continue;

        const source = self.bodies.get(c.id) orelse continue;
        if (!try self.resample(self.bodies.get(target_id).?, source)) continue;

        const share = Momentum.of(source);
        const target = self.bodies.get(target_id).?;
        for (self.resampled.items) |v| _ = try target.grid.set(self.gpa, v.coord, v.mat);

        rests_on_static = rests_on_static and source.rests_on_static;
        self.removeBody(c.id);

        linear = linear.add(share.linear);
        spin = spin.add(share.spin).add(share.pos.sub(start.pos).cross(share.linear));
        absorbed += 1;
    }

    if (absorbed == 0) return;

    const target = self.bodies.get(target_id).?;
    target.dirty = true;
    target.recomputeMass();
    target.vel = if (target.mass > 0) linear.scale(1.0 / target.mass) else .zero;
    target.omega = target.invInertiaWorld().mulVec(spin);
    target.asleep = true;
    target.sleep_timer = config.sleep_time;
    target.settle_timer = 0;
    target.rests_on_static = rests_on_static;
    stats.bodies_merged += absorbed;
}

/// Whether group `root` holds anything besides its root.
fn hasSibling(rubble: []Rubble, root: u32) bool {
    for (0..rubble.len) |i| {
        if (i != root and groupRoot(rubble, @intCast(i)) == root) return true;
    }
    return false;
}

/// Merge each group of adjacent sleeping rubble into its largest member.
///
/// Groups beyond `config.max_merges_per_frame` are left for a later frame and
/// counted in `Stats.merges_deferred`: a full budget is a decision, not an
/// error.
///
/// Errors: `error.OutOfMemory` from collecting candidates or from a merge.
fn mergeRubble(self: *World, stats: *Stats) !void {
    try self.collectRubble();
    groupRubble(self.rubble.items);

    var done: u32 = 0;
    for (0..self.rubble.items.len) |i| {
        if (groupRoot(self.rubble.items, @intCast(i)) != i) continue;
        if (!hasSibling(self.rubble.items, @intCast(i))) continue;
        if (done >= config.max_merges_per_frame) {
            stats.merges_deferred += 1;
            continue;
        }
        try self.mergeGroup(@intCast(i), stats);
        done += 1;
    }
}

/// Wake every sleeping dynamic body whose bounds meet `box` and whose support
/// verdict could change because of it, except slot `except`.
///
/// A sleeper already recorded as resting on static geometry is left alone: its
/// verdict is already the one it would earn again, and waking it would only
/// restart the settle timer it is running down.
fn wakeOverlapping(self: *World, box: Body.Aabb, except: usize) void {
    for (0..self.bodies.slotCount()) |slot| {
        if (slot == except) continue;
        const other = self.bodies.atSlot(slot) orelse continue;
        if (other.kind != .dynamic or !other.asleep) continue;
        if (other.rests_on_static) continue;
        const other_box = other.worldAabb() orelse continue;
        if (!box.overlaps(other_box)) continue;
        other.wake();
    }
}

/// Convert every sleeping, statically supported body that has waited out
/// `config.settle_time` back into static geometry.
///
/// `Body.settled` is what stops `collapse` promoting it straight back to
/// dynamic on the next relabel. Mass properties are recomputed in place rather
/// than through `dirty`, because nothing else about the body is stale and
/// marking it dirty would buy a relabel of unchanged voxels.
///
/// Settling changes what the bodies resting *on* this one are resting on, and
/// their own support verdict was recorded while it was still dynamic, so they
/// are woken to earn a new one. That is what lets a heap settle upwards a layer
/// at a time.
///
/// Complexity: O(slots), plus O(slots) per body settled.
fn settleBodies(self: *World, stats: *Stats) void {
    for (0..self.bodies.slotCount()) |slot| {
        const body = self.bodies.atSlot(slot) orelse continue;
        if (body.kind != .dynamic or !body.asleep) continue;
        if (!body.rests_on_static) continue;
        if (body.settle_timer < config.settle_time) continue;

        const box = (body.worldAabb() orelse continue).expand(merge_reach);
        body.kind = .static;
        body.settled = true;
        body.recomputeMass();
        stats.bodies_settled += 1;
        self.wakeOverlapping(box, slot);
    }
}

/// Run the debris lifecycle for this frame: refresh the support verdicts, merge
/// adjacent sleeping rubble, then settle what has waited long enough.
///
/// Merging runs first so a body that has just absorbed its neighbours settles as
/// one piece, rather than the pieces settling separately and never merging.
///
/// Errors: `error.OutOfMemory` from the phase's scratch lists or from growing a
/// merged body's grid.
fn debris(self: *World, stats: *Stats) !void {
    const zone = profile.begin(.debris);
    defer zone.end();

    try self.updateSupport();
    try self.mergeRubble(stats);
    self.settleBodies(stats);
}

// -- frame -------------------------------------------------------------------

/// Advance the world by `config.dt`.
///
/// Runs the phases described at the top of this file and returns what happened.
/// Bodies created by collapse are not relabelled again until the following
/// frame, and debris settled or merged at the end of one frame is first seen by
/// the next.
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

    try self.debris(&stats);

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
    profile.count(.bodies_settled, stats.bodies_settled);
    profile.count(.bodies_merged, stats.bodies_merged);

    self.frame += 1;
    self.last = stats;
    return stats;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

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

/// Add a loose box of `mat` spanning voxels `[0, hi]`, with its centre of mass
/// placed at `pos`, and hand back its handle.
fn addBlock(w: *World, hi: IVec3, pos: Vec3, mat: u8) !Body.Id {
    const id = try w.addBody(.dynamic);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.zero, hi, mat);
    try body.refresh(w.gpa);
    body.pos = pos;
    body.dirty = false;
    return id;
}

/// Put `id` straight to sleep, as the solver's sleep bookkeeping would, without
/// simulating the frames it takes to get there.
fn forceAsleep(w: *World, id: Body.Id, supported: bool) void {
    const body = w.get(id).?;
    body.vel = .zero;
    body.omega = .zero;
    body.asleep = true;
    body.sleep_timer = config.sleep_time;
    body.settle_timer = 0;
    body.rests_on_static = supported;
}

test "a body asleep on static ground becomes static and stays static" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 0.16, 0), material.concrete);

    var settled_at: ?usize = null;
    for (0..300) |frame| {
        _ = try w.step();
        if (settled_at == null and w.get(id).?.kind == .static) settled_at = frame;
    }

    try testing.expect(settled_at != null);
    try testing.expect(w.get(id).?.settled);
    try testing.expectEqual(@as(f32, 0), w.get(id).?.inv_mass);

    w.get(id).?.dirty = true;
    const stats = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(id).?.kind);
    try testing.expectEqual(@as(u32, 0), stats.splits);
}

test "a settled body that is shot relabels and falls again" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try addBlock(&w, IVec3.init(2, 4, 2), Vec3.init(0, 0.26, 0), material.concrete);
    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(id).?.kind);

    const middle = w.get(id).?.voxelCenterWorld(IVec3.init(1, 2, 1));
    _ = w.carveSphere(middle, 1.8 * config.voxel_size);
    try testing.expect(!w.get(id).?.settled);

    const split = try w.step();
    try testing.expectEqual(@as(u32, 1), split.splits);
    try testing.expectEqual(@as(u32, 1), split.fragments_created);

    var it = w.bodies.iterator();
    while (it.next()) |e| {
        try testing.expectEqual(Body.Kind.dynamic, e.ptr.kind);
        try testing.expect(!e.ptr.settled);
    }
}

test "a body resting on a dynamic body settles only after the one under it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const lower = try addBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 0.26, 0), material.concrete);
    const upper = try addBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 0.77, 0), material.concrete);

    var lower_at: ?usize = null;
    var upper_at: ?usize = null;
    for (0..900) |frame| {
        _ = try w.step();
        if (lower_at == null and w.get(lower).?.kind == .static) lower_at = frame;
        if (upper_at == null and w.get(upper).?.kind == .static) upper_at = frame;
    }

    try testing.expect(lower_at != null);
    try testing.expect(upper_at != null);
    try testing.expect(upper_at.? > lower_at.?);
}

test "adjacent sleeping rubble merges into the largest member" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try addBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1, 0), material.concrete);
    forceAsleep(&w, big, true);
    forceAsleep(&w, small, true);

    const before = w.get(big).?.mass + w.get(small).?.mass;
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 1), stats.bodies_merged);
    try testing.expectEqual(@as(u32, 0), stats.merges_deferred);
    try testing.expect(w.get(small) == null);

    const merged = w.get(big).?;
    try testing.expectEqual(@as(u64, 63), merged.grid.solid);
    try testing.expect(merged.asleep);
    try testing.expectApproxEqAbs(before, merged.mass, material.physical.density(material.concrete) * config.voxelVolume());
}

test "a merged body does not come apart again" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try addBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1, 0), material.concrete);
    forceAsleep(&w, big, true);
    forceAsleep(&w, small, true);
    _ = try w.step();

    for (0..30) |_| {
        const stats = try w.step();
        try testing.expectEqual(@as(u32, 0), stats.splits);
        try testing.expectEqual(@as(u32, 0), stats.fragments_created);
        try testing.expectEqual(@as(u32, 1), stats.bodies);
    }
    try testing.expect(w.get(big) != null);
}

test "rubble touching only at a corner does not merge" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try addBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1.35, 0), material.concrete);
    forceAsleep(&w, big, true);
    forceAsleep(&w, small, true);

    const stats = try w.step();

    try testing.expectEqual(@as(u32, 0), stats.bodies_merged);
    try testing.expect(w.get(small) != null);
}

test "a body too large for its material's rubble threshold never merges" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try addBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 1, 0), material.concrete);
    const small = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.45, 1, 0), material.concrete);
    forceAsleep(&w, big, true);
    forceAsleep(&w, small, true);

    try testing.expect(w.get(big).?.grid.solid > material.fracture.rubbleThreshold(material.concrete));
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 0), stats.bodies_merged);
    try testing.expect(w.get(small) != null);
}

test "merging beyond the per-frame budget is deferred, not dropped" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const groups = config.max_merges_per_frame + 2;
    var pairs: [config.max_merges_per_frame + 2]Body.Id = undefined;
    for (0..groups) |i| {
        const y = 1.0 + @as(f32, @floatFromInt(i));
        pairs[i] = try addBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, y, 0), material.concrete);
        const other = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, y, 0), material.concrete);
        forceAsleep(&w, pairs[i], true);
        forceAsleep(&w, other, true);
    }

    const first = try w.step();
    try testing.expectEqual(config.max_merges_per_frame, first.bodies_merged);
    try testing.expectEqual(@as(u32, 2), first.merges_deferred);

    const second = try w.step();
    try testing.expectEqual(@as(u32, 2), second.bodies_merged);
    try testing.expectEqual(@as(u32, 0), second.merges_deferred);
    try testing.expectEqual(@as(u32, groups), w.bodies.count());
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
        try testing.expectEqual(a.bodies_settled, b.bodies_settled);
        try testing.expectEqual(a.bodies_merged, b.bodies_merged);
        try testing.expectEqual(a.merges_deferred, b.merges_deferred);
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
