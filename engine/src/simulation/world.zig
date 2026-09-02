//! The whole simulated world: the physics registry, the destruction scratch,
//! and the frame that sequences them.
//!
//! `physics` holds the bodies and the contact graph; `scratch` holds what the
//! destruction phases reuse; this struct owns the phase order, the worker pool
//! and what one frame did.
//!
//!   pipeline    the eleven phases and their order
//!   kinematic, sensors   phases of their own
//!   stats       what one frame did
//!
//! Callers edit voxels, directly or through `carveSphere`, then call `step`
//! once per fixed timestep.
//!
//! A `World` holding a body must not be copied or moved: every body's grid
//! points into the chunk pool. Build one in place and pass it by pointer; see
//! AGENTS.md invariant 9.
//!
//! Thread safety: owned by one thread. `step` may hand parts of a phase to
//! workers, and joins them before it returns.
const std = @import("std");
const core = @import("core");
const voxel = @import("voxel");

const config = core.constants;
const math = core.math;
const profile = core.profile;

const damage = @import("destruction").damage;
const destruction_scratch = @import("destruction").Scratch;
const narrowphase = @import("physics").narrowphase;
const PhysicsWorld = @import("physics").World;
const query = @import("physics").query;
const Body = @import("physics").Body;
const sensors = @import("sensors.zig");
const step_mod = @import("pipeline.zig");

const Vec3 = math.Vec3;

const World = @This();

pub const Stats = @import("core").Stats;
pub const Threads = @import("jobs");
pub const Scratch = destruction_scratch;
pub const SensorEvent = sensors.SensorEvent;

/// The allocator every phase draws from, the same one `physics` holds.
gpa: std.mem.Allocator,
/// The bodies, the contact graph and the broadphase tree.
physics: PhysicsWorld,
/// What the destruction phases reuse between frames.
scratch: Scratch,

frame: u64 = 0,
last: Stats = .{},

/// How the parallel phases fan out, or null to run every phase on the calling
/// thread. Set by `useThreads`.
threads: ?Threads = null,
/// Per-worker contact storage for the threaded contact phase. Present exactly
/// when `threads` is.
contact_scratch: ?narrowphase.Scratch = null,

/// What overlapped a `.sensor` body during the most recent `step`, in slot
/// order of the sensor and then of the other body.
///
/// Rebuilt every step, so it describes that frame and no other. Read it after
/// `step` returns; a query is what to use at any other time.
sensor_events: std.ArrayList(SensorEvent) = .empty,

/// Create an empty world with every frame-loop budget reserved.
///
/// Errors: `error.OutOfMemory`.
pub fn init(gpa: std.mem.Allocator) !World {
    var w: World = .{
        .gpa = gpa,
        .physics = try PhysicsWorld.init(gpa),
        .scratch = undefined,
    };
    errdefer w.physics.deinit();
    w.scratch = try Scratch.init(gpa);
    errdefer w.scratch.deinit(gpa);
    try w.sensor_events.ensureTotalCapacity(gpa, config.budget.sensor_events);
    return w;
}

pub fn deinit(self: *World) void {
    const gpa = self.gpa;
    self.releaseThreads();
    self.sensor_events.deinit(gpa);
    self.scratch.deinit(gpa);
    self.physics.deinit();
    self.* = undefined;
}

/// Return the simulator. Exists so runtime can handle either `World` or a
/// higher authored world that owns one.
pub fn simWorld(self: *World) *World {
    return self;
}

/// Workers to ask `useThreads` for, given a requested count.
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

/// Advance the world by `config.dt`. See `pipeline.zig`.
pub const step = step_mod.run;

// -- the registry ------------------------------------------------------------

/// Create an empty body of the given kind. See `physics/world/world.zig`.
pub fn addBody(self: *World, kind: Body.Kind) !Body.Id {
    return self.physics.addBody(kind);
}

/// Resolve a handle, or null if the body is gone.
pub fn get(self: *World, id: Body.Id) ?*Body {
    return self.physics.get(id);
}

/// Destroy a body and return its chunks to the pool.
pub fn removeBody(self: *World, id: Body.Id) void {
    self.physics.removeBody(id);
}

/// Number of dynamic bodies. O(bodies).
pub fn dynamicCount(self: *World) u32 {
    return self.physics.dynamicCount();
}

/// The body whose solid voxel contains `point`, or null.
pub fn bodyAt(self: *World, point: Vec3) ?Body.Id {
    return self.physics.bodyAt(point);
}

/// Mark the broadphase tree as no longer describing the world.
///
/// `step`, `addBody`, `removeBody` and `carveSphere` do this themselves. Call it
/// after editing a body's voxels directly, which the world cannot see; see
/// AGENTS.md invariant 21.
pub fn invalidateIndex(self: *World) void {
    self.physics.invalidateIndex();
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
///
/// Leaves `.kinematic` and `.sensor` bodies alone, as `destruction/impact.zig`
/// does: both are driven by code rather than by the simulation, and neither has
/// anything that would rebuild a collision volume with a hole in it. Carving one
/// would also move it, because the `refresh` that follows shifts `pos` by the
/// centre-of-mass delta the removal caused.
pub fn carveSphere(self: *World, center: Vec3, radius: f32) u32 {
    self.physics.index_stale = true;
    var removed: u32 = 0;
    defer profile.count(.carved_voxels, removed);

    var it = self.physics.bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        if (body.kind == .kinematic or body.kind == .sensor) continue;
        const box = body.worldAabb() orelse continue;
        const closest = Vec3.init(
            std.math.clamp(center.x, box.min.x, box.max.x),
            std.math.clamp(center.y, box.min.y, box.max.y),
            std.math.clamp(center.z, box.min.z, box.max.z),
        );
        if (closest.sub(center).lenSq() > radius * radius) continue;

        const res = damage.carveSphere(body, center, radius);
        if (res.removed > 0) {
            removed += res.removed;
            body.wake();
            self.physics.disturbOverlapping(box.expand(config.voxel_size), e.id);
        }
    }
    return removed;
}

// -- queries -----------------------------------------------------------------

/// Nearest hit along `ray`. Illegal inside a step phase, and asserts it.
pub fn raycast(self: *World, ray: query.Ray, filter: query.Filter) ?query.Hit {
    return self.physics.raycast(ray, filter);
}

/// Every body along `ray`, nearest first, into `out`.
pub fn raycastAll(
    self: *World,
    ray: query.Ray,
    filter: query.Filter,
    out: []query.Hit,
) query.Results(query.Hit) {
    return self.physics.raycastAll(ray, filter, out);
}

/// First time of impact of `shape` swept along `dir`.
pub fn sweep(
    self: *World,
    shape: query.Shape,
    origin: Vec3,
    dir: Vec3,
    max_distance: f32,
    filter: query.Filter,
) ?query.Hit {
    return self.physics.sweep(shape, origin, dir, max_distance, filter);
}

/// Every body inside `box`, into `out`.
pub fn overlapAabb(
    self: *World,
    box: Body.Aabb,
    filter: query.Filter,
    out: []query.Overlap,
) query.Results(query.Overlap) {
    return self.physics.overlapAabb(box, filter, out);
}

/// Every body inside the sphere at `center`, into `out`.
pub fn overlapSphere(
    self: *World,
    center: Vec3,
    radius: f32,
    filter: query.Filter,
    out: []query.Overlap,
) query.Results(query.Overlap) {
    return self.physics.overlapSphere(center, radius, filter, out);
}

// -- test helpers ------------------------------------------------------------

/// Fill `w` with a static floor and two layers of loose blocks above it.
pub fn testAddPile(w: *World, blocks: i32) !void {
    return PhysicsWorld.testAddPile(&w.physics, blocks);
}

/// Add a loose box of `mat` spanning voxels `[0, hi]`, centred at `pos`.
pub fn testAddBlock(w: *World, hi: math.IVec3, pos: Vec3, mat: u8) !Body.Id {
    return PhysicsWorld.testAddBlock(&w.physics, hi, pos, mat);
}

/// A refreshed 4x4x4 body of `kind` centred at `at`.
pub fn testAddCube(w: *World, kind: Body.Kind, at: Vec3) !Body.Id {
    return PhysicsWorld.testAddCube(&w.physics, kind, at);
}

/// Put `id` straight to sleep, as the solver's sleep bookkeeping would.
pub fn testForceAsleep(w: *World, id: Body.Id, supported: bool) void {
    PhysicsWorld.testForceAsleep(&w.physics, id, supported);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = voxel.material;
const IVec3 = math.IVec3;

test "a world reserves its budgets and starts empty" {
    var w = try init(testing.allocator);
    defer w.deinit();

    try testing.expectEqual(@as(u32, 0), w.physics.bodies.count());
    try testing.expect(w.scratch.dirty.capacity >= config.budget.bodies);
    try testing.expect(w.sensor_events.capacity >= config.budget.sensor_events);
}

test "carving disturbs a settled neighbour but leaves an awake one alone" {
    var w = try init(testing.allocator);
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

test "carving leaves a kinematic body alone, as the impact phase does" {
    var w = try init(testing.allocator);
    defer w.deinit();

    const driven = try testAddBlock(&w, IVec3.init(5, 5, 5), Vec3.init(0, 5, 0), material.concrete);
    w.get(driven).?.kind = .kinematic;
    const before = w.get(driven).?.grid.solid;
    const pos = w.get(driven).?.pos;

    try testing.expectEqual(@as(u32, 0), w.carveSphere(pos, config.voxel_size * 2));
    try testing.expectEqual(before, w.get(driven).?.grid.solid);
    try testing.expect(w.get(driven).?.pos.eqlApprox(pos, 1e-6));
}
