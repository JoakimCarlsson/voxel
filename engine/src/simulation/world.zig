//! The body registry, and the storage every phase of a frame works on.
//!
//! `World` owns the bodies, the chunk pool they draw from, this frame's contact
//! list, the warm-start cache and the spatial index. Each phase of a frame is
//! its own module under `sim/`; `World` is the state they share plus the API a
//! game calls.
//!
//!   step      the eleven phases and their order
//!   collapse, kinematic, sensors, debris/   the phases themselves
//!   index     keeping `bvh` describing the current poses
//!   queries   the CPU query wrappers, re-exported here as methods
//!   Stats     what one frame did
//!   Threads   how the parallel phases fan out
//!
//! Callers edit voxels (directly or via `carveSphere`), then call `step` once
//! per fixed timestep.
//!
//! # Handles
//!
//! Collapse creates and destroys bodies inside a step, so a `*Body` obtained
//! before one may dangle after it. Hold `Body.Id` across a step and re-resolve
//! with `get`; see AGENTS.md invariant 1.
//!
//! A `World` holding a body must not be copied or moved: every body's grid
//! points into `pool`. Build one in place and pass it by pointer; see AGENTS.md
//! invariant 9.
//!
//! # Allocation
//!
//! `init` reserves every frame-loop budget from `config.budget`, so the frame
//! loop itself does not allocate. A full budget is not an error: the phase that
//! hits one records it in `Stats`; see AGENTS.md invariant 4.
//!
//! # Queries
//!
//! `raycast`, `raycastAll`, `sweep`, `overlapAabb` and `overlapSphere` are
//! `sim/queries.zig`, re-exported here. They are illegal inside a step phase and
//! assert it; see AGENTS.md invariant 18.
//!
//! Thread safety: a `World` is owned by one thread. `step` may hand parts of a
//! phase to workers, and joins them before it returns.
const std = @import("std");
const config = @import("core").constants;
const debris = @import("../destruction/debris.zig");
const edit = @import("../destruction/damage.zig");
const index = @import("../physics/world/broadphase_index.zig");
const island = @import("../physics/dynamics/island.zig");
const manifold = @import("../physics/collision/manifold/manifold.zig");
const material = @import("voxel").material;
const math = @import("core").math;
const profile = @import("core").profile;
const queries = @import("queries.zig");
const sensors = @import("sensors.zig");
const step_mod = @import("pipeline.zig");
const Body = @import("../physics/body/rigid_body.zig");
const Bvh = @import("../physics/collision/broadphase/bvh.zig");
const Cache = @import("../physics/collision/manifold/cache.zig");
const Chunk = @import("voxel").Chunk;
const Contact = @import("../physics/collision/narrowphase/contact.zig");
const narrowphase = @import("../physics/collision/narrowphase/narrowphase.zig");

const Vec3 = math.Vec3;

const World = @This();

pub const Stats = @import("stats.zig");
pub const Threads = @import("jobs");
pub const SensorEvent = sensors.SensorEvent;

gpa: std.mem.Allocator,
pool: Chunk.Pool = .empty,
bodies: Body.Map,
/// This frame's per-voxel contacts, as the narrowphase produced them and before
/// reduction. The solver is given `manifolds.points` instead.
contact_list: Contact.List = .empty,
/// This frame's manifolds and the points they kept. `manifolds.points` is the
/// contact list every phase after reduction reads.
manifolds: manifold.Manifolds = .empty,
cache: Cache = .{},
island_set: island.Set = .empty,
frame: u64 = 0,
last: Stats = .{},

/// How the parallel phases fan out, or null to run every phase on the calling
/// thread. Set by `useThreads`.
threads: ?Threads = null,
/// Per-worker contact storage for the threaded contact phase. Present exactly
/// when `threads` is.
contact_scratch: ?narrowphase.Scratch = null,

/// Scratch list of dirty body handles, snapshotted at the start of the collapse
/// phase. Reused every frame so the phase does not allocate.
dirty: std.ArrayList(Body.Id) = .empty,

/// Per-slot support state, rebuilt from the contact list at the start of the
/// debris phase. Reused every frame so the phase does not allocate.
support: std.ArrayList(debris.Support) = .empty,
/// The debris phase's merge candidates, in slot order. Reused every frame so
/// the phase does not allocate.
rubble: std.ArrayList(debris.Rubble) = .empty,
/// Scratch for one body's voxels resampled into another body's lattice. Reused
/// every frame so the phase does not allocate.
resampled: std.ArrayList(debris.Voxel) = .empty,

/// What overlapped a `.sensor` body during the most recent `step`, in slot
/// order of the sensor and then of the other body.
///
/// Rebuilt every step, so it describes that frame and no other. Read it after
/// `step` returns; a query is what to use at any other time.
sensor_events: std.ArrayList(SensorEvent) = .empty,

/// BVH over every body's world bounding box, shared by pair finding and the
/// query API. See `sim/index.zig` for when it is rebuilt.
bvh: Bvh = .{},

/// Whether `bvh` describes a world that has since changed. The next query
/// rebuilds it; the index phase rebuilds it unconditionally.
index_stale: bool = true,

/// Set while a `step` phase is running. Queries assert it is clear.
in_step: bool = false,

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
    try w.support.ensureTotalCapacity(gpa, config.budget.bodies);
    try w.rubble.ensureTotalCapacity(gpa, config.budget.fragments);
    try w.resampled.ensureTotalCapacity(gpa, material.fracture.max_rubble_threshold);
    try w.sensor_events.ensureTotalCapacity(gpa, config.budget.sensor_events);
    try w.island_set.reserve(gpa);
    try w.bvh.reserve(gpa);
    try w.pool.addCapacity(gpa, config.budget.chunks);
    return w;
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
    self.support.deinit(self.gpa);
    self.rubble.deinit(self.gpa);
    self.resampled.deinit(self.gpa);
    self.sensor_events.deinit(self.gpa);
    self.bvh.deinit(self.gpa);
    self.pool.deinit(self.gpa);
    self.* = undefined;
}

/// Workers to ask `useThreads` for, given a requested count. See
/// `Threads.workerCount`.
pub const workerCount = Threads.workerCount;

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
    const pool = Threads.open(io, workers);
    self.contact_scratch = try narrowphase.Scratch.open(self.gpa, pool.workers);
    self.threads = pool;
}

fn releaseThreads(self: *World) void {
    if (self.contact_scratch) |*scratch| scratch.close(self.gpa);
    self.contact_scratch = null;
    self.threads = null;
}

/// Advance the world by `config.dt`. See `sim/step.zig`.
pub const step = step_mod.run;

/// Mark `bvh` as no longer describing the world.
///
/// `step`, `addBody`, `removeBody` and `carveSphere` do this themselves. Call it
/// after editing a body's voxels directly through `voxel/edit.zig`, which
/// `World` cannot see; see AGENTS.md invariant 21.
pub const invalidateIndex = index.invalidate;

pub const raycast = queries.raycast;
pub const raycastAll = queries.raycastAll;
pub const sweep = queries.sweep;
pub const overlapAabb = queries.overlapAabb;
pub const overlapSphere = queries.overlapSphere;

// -- the registry ------------------------------------------------------------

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
pub fn disturbOverlapping(self: *World, box: Body.Aabb, except: Body.Id) void {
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

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const IVec3 = math.IVec3;

/// Fill `w` with a static floor and two layers of loose blocks above it.
/// Shared by the phase modules' tests.
pub fn testAddPile(w: *World, blocks: i32) !void {
    const floor = try w.addBody(.static);
    {
        const body = w.get(floor).?;
        body.anchor_below = 1;
        _ = try body.fillBox(w.gpa, IVec3.init(-4, 0, -4), IVec3.init(20, 1, 20), material.concrete);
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
                _ = try body.fillBox(w.gpa, IVec3.zero, IVec3.init(2, 2, 2), material.concrete);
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

/// Add a loose box of `mat` spanning voxels `[0, hi]`, with its centre of mass
/// placed at `pos`, and hand back its handle.
pub fn testAddBlock(w: *World, hi: IVec3, pos: Vec3, mat: u8) !Body.Id {
    const id = try w.addBody(.dynamic);
    const body = w.get(id).?;
    _ = try body.fillBox(w.gpa, IVec3.zero, hi, mat);
    try body.refresh(w.gpa);
    body.pos = pos;
    body.dirty = false;
    return id;
}

/// A refreshed 4x4x4 body of `kind` centred at `at`.
pub fn testAddCube(w: *World, kind: Body.Kind, at: Vec3) !Body.Id {
    const id = try w.addBody(kind);
    const body = w.get(id).?;
    _ = try body.fillBox(w.gpa, IVec3.zero, IVec3.init(3, 3, 3), material.concrete);
    try body.refresh(w.gpa);
    body.pos = at;
    body.dirty = false;
    return id;
}

/// Put `id` straight to sleep, as the solver's sleep bookkeeping would, without
/// simulating the frames it takes to get there.
pub fn testForceAsleep(w: *World, id: Body.Id, supported: bool) void {
    const body = w.get(id).?;
    body.vel = .zero;
    body.omega = .zero;
    body.asleep = true;
    body.sleep_timer = config.sleep_time;
    body.settle_timer = 0;
    body.rests_on_static = supported;
}

test "world init preallocates its budgets" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    try testing.expect(w.contact_list.capacity >= config.budget.contacts);
    try testing.expect(w.manifolds.items.capacity >= config.budget.manifolds);
    try testing.expect(w.manifolds.points.capacity >= config.budget.manifold_points);
    try testing.expect(w.dirty.capacity >= config.budget.bodies);
    try testing.expectEqual(@as(u32, 0), w.bodies.count());
}

test "a removed body stops resolving and its slot may be recycled" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 5, 0), material.concrete);
    try testing.expect(w.get(id) != null);

    w.removeBody(id);
    try testing.expect(w.get(id) == null);
    w.removeBody(id);
    try testing.expectEqual(@as(u32, 0), w.bodies.count());
}

test "bodyAt finds the body holding a point and nothing in open space" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try testAddBlock(&w, IVec3.init(3, 3, 3), Vec3.init(0, 5, 0), material.concrete);
    const inside = w.get(id).?.pos;

    try testing.expect(w.bodyAt(inside).?.eql(id));
    try testing.expect(w.bodyAt(inside.add(Vec3.init(0, 100, 0))) == null);
}

test "dynamicCount counts only dynamic bodies" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    _ = try w.addBody(.static);
    _ = try w.addBody(.dynamic);
    _ = try w.addBody(.dynamic);
    _ = try w.addBody(.kinematic);
    _ = try w.addBody(.sensor);

    try testing.expectEqual(@as(u32, 2), w.dynamicCount());
}

test "carving disturbs a settled neighbour but leaves an awake one alone" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const target = try testAddBlock(&w, IVec3.init(5, 5, 5), Vec3.init(0, 5, 0), material.concrete);
    const settled = try testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 5, 0), material.concrete);
    w.get(settled).?.kind = .static;
    w.get(settled).?.settled = true;
    testForceAsleep(&w, target, true);

    _ = w.carveSphere(w.get(target).?.pos, config.voxel_size * 2);

    try testing.expectEqual(Body.Kind.dynamic, w.get(settled).?.kind);
    try testing.expect(!w.get(settled).?.settled);
    try testing.expect(!w.get(settled).?.asleep);
}

test "carving in open space removes nothing" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try testAddBlock(&w, IVec3.init(3, 3, 3), Vec3.init(0, 5, 0), material.concrete);

    try testing.expectEqual(@as(u32, 0), w.carveSphere(Vec3.init(0, 500, 0), 1.0));
}
