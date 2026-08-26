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
//!   1. kinematic  advance code-driven bodies from their own velocities
//!   2. collapse   fail every dirty body's overloaded voxels, relabel it, and
//!                  split off unsupported components
//!   3. refresh    rebuild derived data for dirty bodies
//!   4. index      rebuild the BVH over body boxes
//!   5. contacts   broadphase and narrowphase
//!   6. reduce     coalesce the per-voxel contacts into per-plane manifolds
//!   7. islands    partition the manifold points into independent groups
//!   8. solve      substepped contact solve, then sleep bookkeeping
//!   9. capture    store impulses for the next frame's warm start
//!  10. impact     fracture what a collision overloaded
//!  11. debris     merge sleeping rubble, settle supported sleepers to static
//!  12. sensors    list what overlaps each sensor body
//!
//! Kinematic bodies move first, so every later phase sees this frame's pose.
//! Impact reads the contact list the solve just wrote and edits voxels, so it
//! runs after the solve and before debris, which decides what may sleep.
//! Debris is second to last: it reads which bodies the solve put to sleep, and
//! the bodies it destroys and converts are first seen by the next frame's
//! collapse. Sensors are last, so the events name bodies that still exist when
//! the caller reads them.
//!
//! Phases are separate functions with no interleaving, which keeps the frame
//! deterministic: the same inputs produce the same outputs.
//!
//! # Threads
//!
//! `useThreads` fans the contact and solve phases out across worker tasks,
//! barriered at the phase boundary: contacts partitioned by first body, the
//! solve by island, both merged in a fixed order. Reduction runs on the calling
//! thread, on the merged contact list. A threaded frame produces the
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
//! # The spatial index
//!
//! `bvh` is a BVH over every body's world bounding box; see `physics/Bvh.zig`.
//! Contact generation and every query read it instead of scanning the registry.
//!
//! It is rebuilt at the index phase, and again on the first query after the
//! world changed. `step`, `addBody`, `removeBody` and `carveSphere` all mark it
//! stale; a voxel edit applied straight to a `Body` does not, so follow one with
//! `invalidateIndex` before querying. Reading `bvh` inside a phase before the
//! index phase gets the previous frame's tree, which is why a query is illegal
//! there at all.
//!
//! # Queries
//!
//! `raycast`, `raycastAll`, `sweep`, `overlapAabb` and `overlapSphere` answer
//! spatial questions on the CPU; `physics/query.zig` holds the contracts. They
//! are illegal inside a `step` phase and assert it, because a phase leaves the
//! world half rebuilt. Call them from the game's `input` hook, from the entity
//! update hook, or anywhere else between steps.
//!
//! Thread safety: a `World` is owned by one thread. `step` may hand parts of a
//! phase to workers, and joins them before it returns.
const std = @import("std");
const config = @import("core/config.zig");
const connectivity = @import("voxel/connectivity.zig");
const contacts = @import("physics/contacts.zig");
const edit = @import("voxel/edit.zig");
const islands = @import("physics/islands.zig");
const material = @import("voxel/material.zig");
const math = @import("core/math.zig");
const profile = @import("core/profile.zig");
const query = @import("physics/query.zig");
const solver = @import("physics/solver.zig");
const stress = @import("voxel/stress.zig");
const Body = @import("voxel/Body.zig");
const Bvh = @import("physics/Bvh.zig");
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
    /// Manifold points solved, which is what reduction handed the solver.
    contacts: u32 = 0,
    /// Contacts generation produced, before reduction.
    contacts_raw: u32 = 0,
    /// Contacts discarded for exceeding `config.budget.contacts`.
    contacts_dropped: u32 = 0,
    /// Contact manifolds reduction produced.
    manifolds: u32 = 0,
    /// Of `contacts`, those on a plane group too small to reduce.
    contacts_unreduced: u32 = 0,
    /// Plane groups discarded, for exceeding `config.budget.manifolds` or for
    /// having had every one of their points dropped. Not an error; see
    /// AGENTS.md invariant 4.
    manifolds_dropped: u32 = 0,
    /// Manifold points discarded for exceeding
    /// `config.budget.manifold_points`. Not an error; see AGENTS.md invariant 4.
    manifold_points_dropped: u32 = 0,
    /// Manifold points that inherited an impulse from the previous frame. A low
    /// ratio on a settled scene means the contact set is unstable.
    warm_started: u32 = 0,
    /// Deepest penetration observed during the solve, in metres.
    max_penetration: f32 = 0,
    /// Voxels the stress pass walked, summed over the bodies it solved.
    stress_voxels_examined: u32 = 0,
    /// Voxels the stress pass removed for carrying more than their material's
    /// strength.
    stress_failures: u32 = 0,
    /// Dirty bodies the stress pass left alone for holding more solid voxels
    /// than `config.budget.stress_voxels`. Not an error; see AGENTS.md
    /// invariant 4.
    stress_bodies_skipped: u32 = 0,
    /// Bodies the impact phase solved, one per collision hard enough to pass
    /// `config.impact_gravities`.
    impact_bodies: u32 = 0,
    /// Voxels the impact phase removed for carrying more than their material's
    /// strength while a collision arrested the body.
    impact_failures: u32 = 0,
    /// Impacts left for a later frame because `config.budget.impact_bodies` was
    /// reached. Not an error; see AGENTS.md invariant 4.
    impact_bodies_deferred: u32 = 0,
    /// Bodies the impact solve left alone for holding more solid voxels than
    /// `config.budget.stress_voxels`. Not an error; see AGENTS.md invariant 4.
    impact_bodies_skipped: u32 = 0,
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
    /// was reached.
    merges_deferred: u32 = 0,
    /// Sensor overlap events recorded this frame, the length of
    /// `World.sensor_events`.
    sensor_events: u32 = 0,
    /// Sensor overlaps that did not fit in `config.budget.sensor_events`. Not
    /// an error; see AGENTS.md invariant 4.
    sensor_events_dropped: u32 = 0,
    /// Nodes in the BVH the index phase built.
    bvh_nodes: u32 = 0,
    /// Longest root-to-leaf path in that tree, in nodes.
    bvh_depth: u32 = 0,
};

/// One sensor body overlapping one other body, for the frame it happened in.
///
/// Handles, so an event stays valid after the step that recorded it.
pub const SensorEvent = struct {
    /// The `.sensor` body that was overlapped.
    sensor: Body.Id,
    /// What overlapped it. Never a sensor; sensors do not report each other.
    other: Body.Id,
};

gpa: std.mem.Allocator,
pool: Chunk.Pool = .empty,
bodies: Body.Map,
/// This frame's per-voxel contacts, as generation produced them and before
/// reduction. The solver is given `manifolds.points` instead.
contact_list: contacts.List = .empty,
/// This frame's manifolds and the points they kept. `manifolds.points` is the
/// contact list every phase after reduction reads.
manifolds: contacts.Manifolds = .empty,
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

/// Working storage for the collapse and impact phases' load solves, reserved
/// for `config.budget.stress_voxels` voxels. Reused every body and every frame
/// so neither solve allocates. See `voxel/stress.zig`.
stress_scratch: stress.Scratch = .{},

/// Hardest closing speed each slot met this frame, in multiples of the speed
/// gravity adds in one `dt`. Rebuilt at the start of the impact phase. Reused
/// every frame so the phase does not allocate.
impact_speed: std.ArrayList(f32) = .empty,
/// The voxels one body was landing on, in the impact phase's contact order.
/// Reused every body so the phase does not allocate.
impact_anchors: std.ArrayList(IVec3) = .empty,

/// Per-slot support state, rebuilt from the contact list at the start of the
/// debris phase. Reused every frame so the phase does not allocate.
support: std.ArrayList(Support) = .empty,
/// The debris phase's merge candidates, in slot order. Reused every frame so
/// the phase does not allocate.
rubble: std.ArrayList(Rubble) = .empty,
/// Scratch for one body's voxels resampled into another body's lattice. Reused
/// every frame so the phase does not allocate.
resampled: std.ArrayList(Voxel) = .empty,

/// What overlapped a `.sensor` body during the most recent `step`, in slot
/// order of the sensor and then of the other body.
///
/// Rebuilt every step, so it describes that frame and no other. Read it after
/// `step` returns; a query is what to use at any other time.
sensor_events: std.ArrayList(SensorEvent) = .empty,

/// BVH over every body's world bounding box, shared by contact generation and
/// the query API. See the module header for when it is rebuilt.
bvh: Bvh = .{},

/// Whether `bvh` describes a world that has since changed. The next query
/// rebuilds it; the index phase rebuilds it unconditionally.
index_stale: bool = true,

/// Set while a `step` phase is running. Queries assert it is clear.
in_step: bool = false,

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
    try w.manifolds.reserve(gpa);
    try w.dirty.ensureTotalCapacity(gpa, config.budget.bodies);
    try w.stress_scratch.reserve(gpa, config.budget.stress_voxels);
    try w.impact_speed.ensureTotalCapacity(gpa, config.budget.bodies);
    try w.impact_anchors.ensureTotalCapacity(gpa, config.budget.manifold_points);
    try w.support.ensureTotalCapacity(gpa, config.budget.bodies);
    try w.rubble.ensureTotalCapacity(gpa, config.budget.fragments);
    try w.resampled.ensureTotalCapacity(gpa, material.fracture.max_rubble_threshold);
    try w.sensor_events.ensureTotalCapacity(gpa, config.budget.sensor_events);
    try w.island_set.reserve(gpa);
    try w.bvh.reserve(gpa);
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
    self.manifolds.deinit(self.gpa);
    self.cache.deinit(self.gpa);
    self.island_set.deinit(self.gpa);
    self.dirty.deinit(self.gpa);
    self.stress_scratch.deinit(self.gpa);
    self.impact_speed.deinit(self.gpa);
    self.impact_anchors.deinit(self.gpa);
    self.support.deinit(self.gpa);
    self.rubble.deinit(self.gpa);
    self.resampled.deinit(self.gpa);
    self.sensor_events.deinit(self.gpa);
    self.bvh.deinit(self.gpa);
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
    self.index_stale = true;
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
    self.index_stale = true;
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
/// dirty, so the next `step` relabels it, and disturbs every sleeping or settled
/// body overlapping one it carved. Never allocates.
///
/// Rejects bodies by bounding box first, so carving in empty space is cheap.
pub fn carveSphere(self: *World, center: Vec3, radius: f32) u32 {
    self.index_stale = true;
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
            self.disturbOverlapping(box.expand(config.voxel_size), e.id);
        }
    }
    return removed;
}

/// The body whose solid voxel contains `point`, or null when the point is in
/// empty space.
///
///   point: world position in metres
///
/// Rejects bodies by bounding box first, so a query in open space costs one box
/// test per body. Ties between overlapping bodies go to the lower slot, so the
/// answer depends on slot order and nothing else. Never allocates.
///
/// Complexity: O(slots).
pub fn bodyAt(self: *World, point: Vec3) ?Body.Id {
    var it = self.bodies.iterator();
    while (it.next()) |e| {
        const box = e.ptr.worldAabb() orelse continue;
        if (point.x < box.min.x or point.x > box.max.x) continue;
        if (point.y < box.min.y or point.y > box.max.y) continue;
        if (point.z < box.min.z or point.z > box.max.z) continue;
        if (e.ptr.grid.isSolid(e.ptr.worldToVoxel(point))) return e.id;
    }
    return null;
}

/// Return `body` to the simulation if the debris phase had settled it into
/// static geometry, restoring its kind, mass properties and sleep state.
///
/// No-op for a body that was never settled.
fn unsettle(body: *Body) void {
    if (!body.settled) return;
    body.kind = .dynamic;
    body.recomputeMass();
    body.wake();
}

/// Wake every resting body whose bounds meet `box`, except `except`.
///
///   box:    world-space region whose geometry has changed
///   except: body to leave alone, normally the one that changed
///
/// Sleeping bodies are woken, settled ones are unsettled. Call after editing or
/// removing voxels something else may have been resting on; `Body.wake` on its
/// own leaves a settled body static.
///
/// Awake bodies and never-settled static ones are skipped before their bounds
/// are read, so no dirty body's grid is scanned.
///
/// Complexity: O(slots).
fn disturbOverlapping(self: *World, box: Body.Aabb, except: Body.Id) void {
    for (0..self.bodies.slotCount()) |slot| {
        if (self.bodies.idAt(slot).eql(except)) continue;
        const other = self.bodies.atSlot(slot) orelse continue;
        if (other.kind == .dynamic and !other.asleep) continue;
        if (other.kind == .static and !other.settled) continue;
        if (other.kind == .kinematic or other.kind == .sensor) continue;
        const other_box = other.worldAabb() orelse continue;
        if (!box.overlaps(other_box)) continue;
        unsettle(other);
        other.wake();
    }
}

// -- collapse ----------------------------------------------------------------

/// Fail one body's overloaded voxels, then relabel its components and split off
/// those that are unsupported.
///
/// The load solve runs first, on the grid as it stands, and removes at most
/// `config.stress_failures_per_step` voxels; see `voxel/stress.zig`. The
/// labelling below then sees those holes like any other, so a body that the
/// solve broke through comes apart by the ordinary rules.
///
/// Only a `.static` body is stressed, per AGENTS.md invariant 27. A body
/// promoted to dynamic here was still static when the solve ran.
///
/// Outcomes of the labelling, in order of precedence:
///   - no components: the body is destroyed.
///   - one component, unanchored, static, not settled: promoted to dynamic in
///     place.
///   - one component otherwise: nothing happens.
///   - several components: the largest anchored one (or simply the largest, if
///     none is anchored) keeps the body and its handle; each other becomes a
///     new dynamic body, is deleted as dust, or is refused for budget. A static
///     body whose kept component is unanchored is promoted in the same pass.
///
/// Neither promotion touches a body with `Body.settled` set.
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

    const stressed = self.stressStanding(body, stats);
    body.overloaded = stressed.failed > 0;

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

/// Run the load solve over `body` under its own weight, and record what it did.
///
/// Only a `.static` body is solved, per AGENTS.md invariant 27; anything else
/// returns an empty result without opening the zone.
fn stressStanding(self: *World, body: *Body, stats: *Stats) stress.Result {
    if (body.kind != .static) return .{};

    const zone = profile.begin(.stress);
    defer zone.end();

    const out = stress.solve(&self.stress_scratch, body, .{
        .anchors = .{ .below = body.anchor_below },
        .limit = config.stress_failures_per_step,
    });

    stats.stress_voxels_examined += out.examined;
    stats.stress_failures += out.failed;
    if (out.skipped) stats.stress_bodies_skipped += 1;
    if (out.examined > 0) profile.count(.stress_bodies, 1);
    profile.count(.stress_bodies_skipped, @intFromBool(out.skipped));
    profile.count(.stress_voxels_examined, out.examined);
    profile.count(.stress_failures, out.failed);
    return out;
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

// -- impact ------------------------------------------------------------------

/// Closing speed at which a contact counts as an impact, in m/s.
///
/// `config.impact_gravities` times the speed gravity adds in one step.
const impact_speed_min: f32 = config.impact_gravities * -config.gravity * config.dt;

/// Fracture every dynamic body a collision overloaded this frame.
///
/// A body whose hardest contact closed slower than `impact_speed_min` is left
/// alone. For the rest, `voxel/stress.zig` runs with the voxels the body landed
/// on as the anchors and the closing speed, in multiples of one step of gravity,
/// as the load scale; voxels over their material's strength are removed, at most
/// `config.impact_failures_per_step` of them. `Body.dirty` and `Body.overloaded`
/// then put the body in the next frame's collapse, which splits it.
///
/// Only `.dynamic` bodies fracture, per AGENTS.md invariant 27, and at most
/// `config.budget.impact_bodies` per frame in slot order; the rest are counted
/// in `stats.impact_bodies_deferred` and left for a later frame.
///
/// Errors: `error.OutOfMemory` only when `impact_speed` needs to grow past the
/// reserved body budget.
///
/// Complexity: O(contacts * bodies fractured + their solid voxels).
fn impact(self: *World, stats: *Stats) !void {
    const zone = profile.begin(.impact);
    defer zone.end();

    try self.measureImpacts();

    var fractured: u32 = 0;
    var it = self.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind != .dynamic) continue;
        const speed = self.impact_speed.items[e.id.index];
        if (speed < impact_speed_min) continue;

        if (fractured >= config.budget.impact_bodies) {
            stats.impact_bodies_deferred += 1;
            continue;
        }
        fractured += 1;

        self.collectImpactAnchors(e.id);
        if (self.impact_anchors.items.len == 0) continue;

        const solved = stress.solve(&self.stress_scratch, e.ptr, .{
            .anchors = .{ .voxels = self.impact_anchors.items },
            .scale = speed / (-config.gravity * config.dt),
            .limit = config.impact_failures_per_step,
        });

        stats.impact_failures += solved.failed;
        if (solved.skipped) stats.impact_bodies_skipped += 1;
        if (solved.examined > 0) stats.impact_bodies += 1;
        profile.count(.impact_bodies, @intFromBool(solved.examined > 0));
        profile.count(.impact_bodies_skipped, @intFromBool(solved.skipped));
        profile.count(.impact_voxels_examined, solved.examined);
        profile.count(.impact_failures, solved.failed);
        if (solved.failed == 0) continue;

        e.ptr.overloaded = true;
        e.ptr.wake();
    }
    profile.count(.impact_bodies_deferred, stats.impact_bodies_deferred);
}

/// Rebuild `impact_speed` from the frame's manifold points, in slot order.
///
/// `Contact.approach_velocity` is negative while closing, so a body's entry is
/// the most negative one over its points, negated. See AGENTS.md invariant 28
/// for why it is that field and not the solved impulse.
///
/// Errors: `error.OutOfMemory` only when `impact_speed` needs to grow past the
/// reserved body budget.
fn measureImpacts(self: *World) !void {
    self.impact_speed.clearRetainingCapacity();
    try self.impact_speed.appendNTimes(self.gpa, 0, self.bodies.slotCount());

    const slice = self.manifolds.points.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const approach = slice.items(.approach_velocity);
    for (0..self.manifolds.points.len) |i| {
        const speed = -approach[i];
        if (speed <= 0) continue;
        for ([2]Body.Id{ a_ids[i], b_ids[i] }) |id| {
            if (id.isNone()) continue;
            const slot = &self.impact_speed.items[id.index];
            slot.* = @max(slot.*, speed);
        }
    }
}

/// Fill `impact_anchors` with the voxels of `id` that its contacts sit on, in
/// contact order.
///
/// A manifold point carries the world centre of the surface voxel of its first
/// body, so the second body's voxel is one step back along the normal. A
/// coordinate that resolves to air is dropped.
fn collectImpactAnchors(self: *World, id: Body.Id) void {
    self.impact_anchors.clearRetainingCapacity();
    const body = self.bodies.get(id) orelse return;

    const slice = self.manifolds.points.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const points = slice.items(.point);
    const normals = slice.items(.normal);
    for (0..self.manifolds.points.len) |i| {
        const on_a = a_ids[i].eql(id);
        if (!on_a and !b_ids[i].eql(id)) continue;
        const world = if (on_a) points[i] else points[i].sub(normals[i].scale(config.voxel_size));
        const v = body.worldToVoxel(world);
        if (!body.grid.isSolid(v)) continue;
        self.impact_anchors.appendAssumeCapacity(v);
    }
}

// -- debris ------------------------------------------------------------------

/// One voxel resampled from one body's lattice into another's.
const Voxel = struct {
    coord: IVec3,
    mat: u8,
};

/// What the frame's contacts said about one body's support. Indexed by slot.
const Support = enum(u8) {
    /// Nothing held this body up this frame. Never settles.
    none,
    /// Every supporting contact was against static geometry or the ground
    /// plane. May settle.
    static_only,
    /// At least one supporting contact was against another dynamic body. Never
    /// settles.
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

/// Largest gap between two rubble bodies' world bounds that still merges, in
/// metres.
const merge_reach: f32 = config.voxel_size;

/// Smallest upward component of a contact normal that counts as holding a body
/// up, dimensionless. cos(60 degrees).
const support_normal_min: f32 = 0.5;

/// Refresh `Body.rests_on_static` for every awake dynamic body.
///
/// Only contacts holding the body up count, per `support_normal_min`; a body
/// merely touched from above or from the side is still supported by whatever is
/// under it. A sleeping body keeps the verdict it earned while awake, because
/// contact generation makes no contacts for it.
///
/// Errors: `error.OutOfMemory` only when `support` needs to grow past the
/// reserved body budget.
///
/// Complexity: O(slots + contacts).
fn updateSupport(self: *World) !void {
    self.support.clearRetainingCapacity();
    try self.support.appendNTimes(self.gpa, .none, self.bodies.slotCount());

    const slice = self.manifolds.points.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    for (0..self.manifolds.points.len) |i| {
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
/// The smallest threshold among the materials the body holds, so a body holding
/// any steel merges only at steel's. Costs one comparison for a body already
/// larger than every threshold, and a pass over the voxels otherwise.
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

/// Union every pair of candidates whose grown bounds overlap. The lower index
/// becomes the root, so the grouping depends on slot order and nothing else.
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

/// Whether `placed` plus `target`'s existing voxels form one 6-connected piece.
///
/// False when `placed` is longer than the largest rubble threshold in the
/// material table. Duplicate coordinates in `placed` count as one voxel.
///
/// Complexity: O(placed^2 * 6).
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

/// Resample `source`'s voxels into `target`'s lattice, leaving them in
/// `self.resampled`. Neither body is modified.
///
/// Returns whether the result is 6-connected to what `target` already holds,
/// which is the caller's cue to commit or skip: an unconnected merge produces a
/// body `collapse` splits apart again on the next frame.
///
/// Resampling goes through `Body.worldToVoxel`, which floors, so the result
/// approximates `source` to within one voxel rather than copying it. Where two
/// of `source`'s voxels land in one target voxel, or one lands on a voxel
/// `target` already holds, the material already in the target lattice wins.
///
/// Errors: `error.OutOfMemory` only when `resampled` needs to grow past the
/// largest rubble threshold in the material table.
///
/// Complexity: O(source voxels), plus `connectedToTarget`.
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
    /// Kilograms.
    mass: f32,
    /// Linear momentum in kg m/s, world space.
    linear: Vec3,
    /// Angular momentum about this body's own centre of mass, in kg m^2/s,
    /// world space. Zero where the inertia tensor cannot be inverted.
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

/// Absorb every other member of group `root` into its largest member, ties to
/// the lowest slot.
///
/// That member keeps the body and its handle, is left dirty, and takes the
/// combined linear momentum over its recomputed mass and the combined angular
/// momentum about its new centre of mass. It stays asleep, restarts its settle
/// timer, and rests on static geometry only if every input did.
///
/// A member whose voxels do not resample onto the target connectedly is left
/// alone. The rest go through `removeBody`, so their handles stop resolving; no
/// other body is woken, since every voxel they held survives in the target.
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
/// counted in `Stats.merges_deferred`.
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

/// Wake every sleeping dynamic body whose bounds meet `box`, except slot
/// `except` and except those already resting on static geometry, whose verdict
/// cannot change and whose settle timer would only be restarted.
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
/// Each one gets `Body.settled`, which keeps `collapse` from promoting it back,
/// and has its mass properties recomputed in place; it is not marked dirty,
/// since its voxels have not changed. Sleepers overlapping it are woken to earn
/// a fresh support verdict, so a heap settles upwards a layer at a time.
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
/// adjacent sleeping rubble, then settle what has waited long enough. Merging
/// runs before settling, so rubble coalesces before it leaves the solver.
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

// -- kinematic and sensors ---------------------------------------------------

/// Advance every kinematic body by `dt` seconds of its own `vel` and `omega`,
/// and disturb anything resting where it now is.
///
/// Runs first, so every later phase sees this frame's pose. Does not mark a
/// body dirty: only its transform moved.
///
/// Complexity: O(slots), plus O(slots) per kinematic body that moved.
fn integrateKinematic(self: *World, dt: f32) void {
    var it = self.bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind != .kinematic) continue;
        if (body.vel.eqlApprox(.zero, 0) and body.omega.eqlApprox(.zero, 0)) continue;
        body.pos = body.pos.add(body.vel.scale(dt));
        body.rot = body.rot.integrate(body.omega, dt);
        const box = body.worldAabb() orelse continue;
        self.disturbOverlapping(box.expand(config.voxel_size), e.id);
    }
}

/// Rebuild `sensor_events` from the current poses.
///
/// One event per (sensor, other) pair whose solid voxels intersect. Sensors do
/// not detect each other, and a sensor with no voxels detects nothing. Events
/// are in slot order of the sensor and then of the other body, so the list is
/// the same on every run.
///
/// Overlaps past `config.budget.sensor_events` are dropped and counted in
/// `stats.sensor_events_dropped`, per AGENTS.md invariant 4.
///
/// Complexity: O(sensors * slots) bounding-box tests, plus a lattice scan of
/// each intersection.
fn updateSensors(self: *World, stats: *Stats) void {
    self.sensor_events.clearRetainingCapacity();
    for (0..self.bodies.slotCount()) |slot| {
        const sensor = self.bodies.atSlot(slot) orelse continue;
        if (sensor.kind != .sensor) continue;
        const box = sensor.worldAabb() orelse continue;
        const sensor_id = self.bodies.idAt(slot);

        for (0..self.bodies.slotCount()) |other_slot| {
            if (other_slot == slot) continue;
            const other = self.bodies.atSlot(other_slot) orelse continue;
            if (other.kind == .sensor) continue;
            const other_box = other.worldAabb() orelse continue;
            if (!box.overlaps(other_box)) continue;
            if (!query.bodiesOverlap(sensor, other)) continue;

            if (self.sensor_events.items.len >= config.budget.sensor_events) {
                stats.sensor_events_dropped += 1;
                continue;
            }
            self.sensor_events.appendAssumeCapacity(.{
                .sensor = sensor_id,
                .other = self.bodies.idAt(other_slot),
            });
        }
    }
    stats.sensor_events = @intCast(self.sensor_events.items.len);
}

// -- the spatial index -------------------------------------------------------

/// Rebuild `bvh` over every body that has solid voxels, in slot order.
///
/// Serial, never allocates, and byte-identical for a given set of bodies.
fn reindex(self: *World) Bvh.Stats {
    self.bvh.clear();
    var it = self.bodies.iterator();
    while (it.next()) |e| {
        const box = e.ptr.worldAabb() orelse continue;
        self.bvh.add(box, e.id.index);
    }
    self.index_stale = false;
    return self.bvh.build();
}

/// Mark `bvh` as no longer describing the world.
///
/// `step`, `addBody`, `removeBody` and `carveSphere` do this themselves. Call it
/// after editing a body's voxels directly through `voxel/edit.zig`, which
/// `World` cannot see; see AGENTS.md invariant 21.
pub fn invalidateIndex(self: *World) void {
    self.index_stale = true;
}

/// Rebuild `bvh` if anything has changed since it was last built.
fn ensureIndex(self: *World) void {
    if (self.index_stale) _ = self.reindex();
}

// -- queries -----------------------------------------------------------------

/// Nearest hit along `ray`. See `physics/query.zig` for the full contract.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn raycast(self: *World, ray: query.Ray, filter: query.Filter) ?query.Hit {
    std.debug.assert(!self.in_step);
    self.ensureIndex();
    return query.raycast(&self.bodies, &self.bvh, ray, filter);
}

/// Every body along `ray`, nearest first, into `out`. See `physics/query.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn raycastAll(
    self: *World,
    ray: query.Ray,
    filter: query.Filter,
    out: []query.Hit,
) query.Results(query.Hit) {
    std.debug.assert(!self.in_step);
    self.ensureIndex();
    return query.raycastAll(&self.bodies, &self.bvh, ray, filter, out);
}

/// First time of impact of `shape` swept along `dir`. See `physics/query.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn sweep(
    self: *World,
    shape: query.Shape,
    origin: Vec3,
    dir: Vec3,
    max_distance: f32,
    filter: query.Filter,
) ?query.Hit {
    std.debug.assert(!self.in_step);
    self.ensureIndex();
    return query.sweep(&self.bodies, &self.bvh, shape, origin, dir, max_distance, filter);
}

/// Every body inside `box`, into `out`. See `physics/query.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn overlapAabb(
    self: *World,
    box: Body.Aabb,
    filter: query.Filter,
    out: []query.Overlap,
) query.Results(query.Overlap) {
    std.debug.assert(!self.in_step);
    self.ensureIndex();
    return query.overlapAabb(&self.bodies, &self.bvh, box, filter, out);
}

/// Every body inside the sphere at `center`, into `out`. See
/// `physics/query.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn overlapSphere(
    self: *World,
    center: Vec3,
    radius: f32,
    filter: query.Filter,
    out: []query.Overlap,
) query.Results(query.Overlap) {
    std.debug.assert(!self.in_step);
    self.ensureIndex();
    return query.overlapSphere(&self.bodies, &self.bvh, center, radius, filter, out);
}

// -- frame -------------------------------------------------------------------

/// Advance the world by `config.dt`.
///
/// Runs the phases described at the top of this file and returns what happened.
/// Bodies created by collapse are not relabelled again until the following
/// frame, and debris settled or merged at the end of one frame is first seen by
/// the next one.
///
/// Errors: `error.OutOfMemory` from collapse, refresh, or an island partition
/// larger than the reserved budgets.
pub fn step(self: *World) !Stats {
    const zone = profile.begin(.simulate);
    defer zone.end();

    self.in_step = true;
    defer self.in_step = false;

    var stats: Stats = .{ .frame = self.frame };

    self.integrateKinematic(config.dt);

    self.dirty.clearRetainingCapacity();
    {
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            if (e.ptr.kind == .kinematic or e.ptr.kind == .sensor) continue;
            if (e.ptr.dirty or e.ptr.overloaded) try self.dirty.append(self.gpa, e.id);
        }
    }
    for (self.dirty.items) |id| try self.collapse(id, &stats);

    {
        const refresh_zone = profile.begin(.refresh);
        defer refresh_zone.end();
        var it = self.bodies.iterator();
        while (it.next()) |e| try e.ptr.refresh(self.gpa);
    }

    const bstats = self.reindex();
    stats.bvh_nodes = bstats.nodes;
    stats.bvh_depth = bstats.depth;

    const cstats = if (self.threads) |t|
        try contacts.generateParallel(&self.bodies, &self.bvh, &self.contact_list, self.gpa, t.io, t.parts)
    else
        try contacts.generate(&self.bodies, &self.bvh, &self.contact_list, self.gpa);
    stats.contacts_raw = cstats.generated;
    stats.contacts_dropped = cstats.dropped;

    const rstats = contacts.reduce(&self.contact_list, &self.manifolds, &self.cache);
    stats.contacts = rstats.points;
    stats.manifolds = rstats.manifolds;
    stats.contacts_unreduced = rstats.unreduced;
    stats.manifolds_dropped = rstats.manifolds_dropped;
    stats.manifold_points_dropped = rstats.points_dropped;
    stats.warm_started = rstats.warm_started;

    try islands.build(&self.island_set, self.gpa, &self.bodies, &self.manifolds.points);

    const sstats = if (self.threads) |t|
        solver.stepThreaded(&self.bodies, &self.manifolds.points, &self.island_set, config.dt, t.io, t.workers)
    else
        solver.step(&self.bodies, &self.manifolds.points, &self.island_set, config.dt);
    stats.awake = sstats.awake;
    stats.asleep = sstats.asleep;
    stats.max_penetration = sstats.max_penetration;

    try self.cache.capture(self.gpa, &self.manifolds.points);

    try self.impact(&stats);

    try self.debris(&stats);
    self.updateSensors(&stats);

    stats.bodies = self.bodies.count();
    stats.dynamic = self.dynamicCount();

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
    profile.count(.bodies_settled, stats.bodies_settled);
    profile.count(.bodies_merged, stats.bodies_merged);

    self.index_stale = true;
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
    try testing.expect(w.manifolds.items.capacity >= config.budget.manifolds);
    try testing.expect(w.manifolds.points.capacity >= config.budget.manifold_points);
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

test "shooting away its support drops settled debris" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const pillar = try w.addBody(.static);
    {
        const body = w.get(pillar).?;
        body.anchor_below = 0;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(0, 0, 0), IVec3.init(2, 19, 2), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = false;
    }
    const top = w.get(pillar).?.voxelCenterWorld(IVec3.init(1, 19, 1));
    const block = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(top.x, top.y + 0.2, top.z), material.concrete);

    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(block).?.kind);
    const y_settled = w.get(block).?.pos.y;

    _ = w.carveSphere(w.get(pillar).?.voxelCenterWorld(IVec3.init(1, 10, 1)), 0.35);

    try testing.expectEqual(Body.Kind.dynamic, w.get(block).?.kind);
    try testing.expect(!w.get(block).?.asleep);
    try testing.expect(!w.get(block).?.settled);
    try testing.expect(w.get(block).?.inv_mass > 0);

    for (0..180) |_| _ = try w.step();
    try testing.expect(w.get(block).?.pos.y < y_settled - 0.5);
}

test "carving one body leaves settled debris elsewhere alone" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const near = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 0.16, 0), material.concrete);
    const far = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(6, 0.16, 0), material.concrete);

    for (0..300) |_| _ = try w.step();
    try testing.expectEqual(Body.Kind.static, w.get(near).?.kind);
    try testing.expectEqual(Body.Kind.static, w.get(far).?.kind);

    _ = w.carveSphere(w.get(near).?.pos, 0.2);

    try testing.expectEqual(Body.Kind.static, w.get(far).?.kind);
    try testing.expect(w.get(far).?.settled);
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
        try testing.expectEqual(a.contacts_raw, b.contacts_raw);
        try testing.expectEqual(a.manifolds, b.manifolds);
        try testing.expectEqual(a.contacts_unreduced, b.contacts_unreduced);
        try testing.expectEqual(a.warm_started, b.warm_started);
        try testing.expectEqualSlices(
            u8,
            std.mem.sliceAsBytes(serial.manifolds.items.items),
            std.mem.sliceAsBytes(parallel.manifolds.items.items),
        );
        try testing.expectEqual(a.awake, b.awake);
        try testing.expectEqual(a.max_penetration, b.max_penetration);
        try testing.expectEqual(a.bodies_settled, b.bodies_settled);
        try testing.expectEqual(a.bodies_merged, b.bodies_merged);
        try testing.expectEqual(a.merges_deferred, b.merges_deferred);
        try testing.expectEqual(a.bvh_nodes, b.bvh_nodes);
        try testing.expectEqual(a.bvh_depth, b.bvh_depth);
        try testing.expectEqualSlices(
            u8,
            std.mem.sliceAsBytes(serial.bvh.nodes.items),
            std.mem.sliceAsBytes(parallel.bvh.nodes.items),
        );
        try testing.expectEqualSlices(u32, serial.bvh.order.items, parallel.bvh.order.items);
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

test "one worker and sixteen build the same tree, byte for byte" {
    var io_a: std.Io.Threaded = .init(testing.allocator, .{});
    defer io_a.deinit();
    var io_b: std.Io.Threaded = .init(testing.allocator, .{});
    defer io_b.deinit();

    var one = try World.init(testing.allocator);
    defer one.deinit();
    try one.useThreads(io_a.io(), 1);
    try addPile(&one, 4);

    var many = try World.init(testing.allocator);
    defer many.deinit();
    try many.useThreads(io_b.io(), 16);
    try addPile(&many, 4);

    for (0..30) |_| {
        _ = try one.step();
        _ = try many.step();
    }

    try testing.expect(one.bvh.nodeCount() > 1);
    try testing.expectEqualSlices(
        u8,
        std.mem.sliceAsBytes(one.bvh.nodes.items),
        std.mem.sliceAsBytes(many.bvh.nodes.items),
    );
    try testing.expectEqualSlices(u32, one.bvh.order.items, many.bvh.order.items);
}

test "every body with voxels is in the index, and nothing else is" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    try addPile(&w, 3);
    _ = try w.addBody(.dynamic);
    _ = try w.step();

    var expected: u32 = 0;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.worldAabb() != null) expected += 1;
    }
    try testing.expectEqual(expected, @as(u32, @intCast(w.bvh.order.items.len)));
    for (w.bvh.order.items) |slot| try testing.expect(w.bodies.atSlot(slot) != null);
}

test "a query after a carve sees the world the carve left" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.init(9, 9, 9), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = false;
    }
    _ = try w.step();

    const ray: query.Ray = .{ .origin = Vec3.init(-5, 0.55, 0.55), .dir = Vec3.init(1, 0, 0) };
    try testing.expect(w.raycast(ray, .{}) != null);

    _ = w.carveSphere(Vec3.init(0.55, 0.55, 0.55), 5.0);
    try testing.expect(w.raycast(ray, .{}) == null);
}

// -- kinematic, sensors and queries ------------------------------------------

/// A dynamic 3x3x3 concrete block whose centre of mass starts at `at`.
fn addCube(w: *World, kind: Body.Kind, at: Vec3) !Body.Id {
    const id = try w.addBody(kind);
    const body = w.get(id).?;
    _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.init(2, 2, 2), material.concrete);
    try body.refresh(w.gpa);
    body.pos = at;
    body.dirty = false;
    return id;
}

test "a kinematic body moves from its own velocity and gravity never touches it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try addCube(&w, .kinematic, Vec3.init(0, 5, 0));
    w.get(id).?.vel = Vec3.init(1, 0, 0);

    for (0..60) |_| _ = try w.step();

    const body = w.get(id).?;
    try testing.expectApproxEqAbs(@as(f32, 1.0), body.pos.x, 1e-3);
    try testing.expectApproxEqAbs(@as(f32, 5.0), body.pos.y, 1e-6);
    try testing.expectApproxEqAbs(@as(f32, 1.0), body.vel.x, 0);
    try testing.expectEqual(@as(f32, 0), body.inv_mass);
    try testing.expectEqual(Body.Kind.kinematic, body.kind);
}

test "a dynamic body resting on a kinematic one does not push it down" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const platform = try addCube(&w, .kinematic, Vec3.init(0, 2, 0));
    const rider = try addCube(&w, .dynamic, Vec3.init(0, 2.4, 0));

    for (0..120) |_| _ = try w.step();

    try testing.expectApproxEqAbs(@as(f32, 2.0), w.get(platform).?.pos.y, 1e-6);
    try testing.expect(w.get(rider).?.pos.y > 2.0);
}

test "a sensor reports what overlaps it and applies no impulse at all" {
    var with = try World.init(testing.allocator);
    defer with.deinit();
    const sensor = try addCube(&with, .sensor, Vec3.init(0, 3, 0));
    const falling = try addCube(&with, .dynamic, Vec3.init(0, 6, 0));

    var without = try World.init(testing.allocator);
    defer without.deinit();
    const alone = try addCube(&without, .dynamic, Vec3.init(0, 6, 0));

    var seen = false;
    for (0..90) |_| {
        _ = try with.step();
        _ = try without.step();
        for (with.sensor_events.items) |e| {
            if (e.sensor.eql(sensor) and e.other.eql(falling)) seen = true;
        }

        const a = with.get(falling).?;
        const b = without.get(alone).?;
        try testing.expectEqual(b.pos, a.pos);
        try testing.expectEqual(b.vel, a.vel);
        try testing.expectEqual(b.rot, a.rot);
        try testing.expectEqual(b.omega, a.omega);
    }

    try testing.expect(seen);
    try testing.expect(with.get(sensor).?.pos.eqlApprox(Vec3.init(0, 3, 0), 0));
}

test "a sensor overlap event names the sensor and the body inside it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const sensor = try addCube(&w, .sensor, Vec3.init(0, 3, 0));
    const inside = try addCube(&w, .dynamic, Vec3.init(0, 3, 0));

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 1), stats.sensor_events);
    try testing.expectEqual(@as(u32, 0), stats.sensor_events_dropped);
    try testing.expect(w.sensor_events.items[0].sensor.eql(sensor));
    try testing.expect(w.sensor_events.items[0].other.eql(inside));

    w.get(inside).?.pos = Vec3.init(0, 40, 0);
    const away = try w.step();
    try testing.expectEqual(@as(u32, 0), away.sensor_events);
}

test "a sensor is never a contact and never joins the solve" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try addCube(&w, .sensor, Vec3.init(0, 3, 0));
    _ = try addCube(&w, .dynamic, Vec3.init(0, 3, 0));

    const stats = try w.step();
    for (0..w.contact_list.len) |i| {
        const c = w.contact_list.get(i);
        try testing.expect(w.get(c.a).?.kind != .sensor);
        if (!c.b.isNone()) try testing.expect(w.get(c.b).?.kind != .sensor);
    }
    try testing.expect(stats.sensor_events > 0);
}

test "a raycast finds the same thing whether the frame was threaded" {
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

test "a query ignores the body it was told to and respects layers" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const near = try addCube(&w, .static, Vec3.init(0, 1, 0));
    const far = try addCube(&w, .static, Vec3.init(3, 1, 0));
    w.get(near).?.layer = 0b01;
    w.get(far).?.layer = 0b10;

    const ray: query.Ray = .{ .origin = Vec3.init(-10, 1, 0), .dir = Vec3.init(1, 0, 0) };
    try testing.expect(w.raycast(ray, .{}).?.body.eql(near));
    try testing.expect(w.raycast(ray, .{ .ignore = near }).?.body.eql(far));
    try testing.expect(w.raycast(ray, .{ .mask = 0b10 }).?.body.eql(far));
}

test "overlapSphere finds what a carve would reach" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const id = try addCube(&w, .static, Vec3.init(0, 1, 0));
    _ = try w.step();

    var out: [4]query.Overlap = undefined;
    const res = w.overlapSphere(Vec3.init(0, 1, 0), 0.2, .{}, &out);
    try testing.expectEqual(@as(usize, 1), res.items.len);
    try testing.expect(res.items[0].body.eql(id));
    try testing.expect(res.items[0].voxels > 0);
}

test "one worker and sixteen reduce to the same manifolds" {
    var io_a: std.Io.Threaded = .init(testing.allocator, .{});
    defer io_a.deinit();
    var io_b: std.Io.Threaded = .init(testing.allocator, .{});
    defer io_b.deinit();

    var one = try World.init(testing.allocator);
    defer one.deinit();
    try one.useThreads(io_a.io(), 1);
    try addPile(&one, 4);

    var many = try World.init(testing.allocator);
    defer many.deinit();
    try many.useThreads(io_b.io(), 16);
    try addPile(&many, 4);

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
            std.mem.sliceAsBytes(one.manifolds.items.items),
            std.mem.sliceAsBytes(many.manifolds.items.items),
        );
        try testing.expectEqualSlices(
            u8,
            std.mem.sliceAsBytes(one.manifolds.points.slice().items(.id)),
            std.mem.sliceAsBytes(many.manifolds.points.slice().items(.id)),
        );
    }
    try testing.expect(solved > 0);
}

test "a body dropped hard enough breaks itself on landing" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const floor = try w.addBody(.static);
    {
        const body = w.get(floor).?;
        body.anchor_below = 1;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(-30, 0, -30), IVec3.init(30, 1, 30), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = false;
    }

    const slab = try addBlock(&w, IVec3.init(1, 60, 1), Vec3.init(0, 6, 0), material.wood);
    w.get(slab).?.vel = Vec3.init(0, -20, 0);
    const before = w.get(slab).?.grid.solid;

    var failures: u32 = 0;
    for (0..120) |_| failures += (try w.step()).impact_failures;

    try testing.expect(failures > 0);
    try testing.expect(w.get(slab) == null or w.get(slab).?.grid.solid < before);
}

test "a body set down gently keeps every voxel" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const floor = try w.addBody(.static);
    {
        const body = w.get(floor).?;
        body.anchor_below = 1;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(-10, 0, -10), IVec3.init(10, 1, 10), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = false;
    }

    const block = try addBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 0.35, 0), material.wood);
    const before = w.get(block).?.grid.solid;

    var failures: u32 = 0;
    for (0..300) |_| failures += (try w.step()).impact_failures;

    try testing.expectEqual(@as(u32, 0), failures);
    try testing.expectEqual(before, w.get(block).?.grid.solid);
}

test "a static body is never fractured by what lands on it" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const floor = try w.addBody(.static);
    {
        const body = w.get(floor).?;
        body.anchor_below = 1;
        _ = try edit.fillBox(w.gpa, body, IVec3.init(-30, 0, -30), IVec3.init(30, 1, 30), material.wood);
        try body.refresh(w.gpa);
        body.dirty = false;
    }
    const before = w.get(floor).?.grid.solid;

    const hammer = try addBlock(&w, IVec3.init(3, 40, 3), Vec3.init(0, 8, 0), material.concrete);
    w.get(hammer).?.vel = Vec3.init(0, -30, 0);

    for (0..120) |_| _ = try w.step();

    try testing.expectEqual(before, w.get(floor).?.grid.solid);
}

test "a fragment collapse split off carries no identity from before the split" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const bar = try w.addBody(.dynamic);
    _ = try edit.fillBox(w.gpa, w.get(bar).?, IVec3.init(0, 0, 0), IVec3.init(11, 1, 1), material.concrete);
    w.get(bar).?.pos = Vec3.init(0, 0.2, 0);

    for (0..20) |_| _ = try w.step();
    try testing.expect(w.last.warm_started > 0);

    var before: std.ArrayList(contacts.PointId) = .empty;
    defer before.deinit(testing.allocator);
    try before.appendSlice(testing.allocator, w.manifolds.points.slice().items(.id));
    try testing.expect(before.items.len > 0);

    const bodies_before = w.bodies.count();
    _ = w.carveSphere(w.get(bar).?.voxelCenterWorld(IVec3.init(6, 0, 0)), 0.16);
    const split = try w.step();
    try testing.expect(split.fragments_created > 0);
    try testing.expect(w.bodies.count() > bodies_before);

    var fresh: u32 = 0;
    for (w.manifolds.points.slice().items(.id)) |id| {
        if (id.a.eql(bar)) continue;
        fresh += 1;
        for (before.items) |was| try testing.expect(!std.meta.eql(was, id));
    }
    try testing.expect(fresh > 0);
}
