//! The body registry and the contact graph every physics phase works on.
//!
//! Owns the bodies, the chunk pool they draw from, this frame's contact list,
//! the warm-start cache, the island set and the broadphase tree. It does not
//! own the frame: `simulation/` decides the phase order and calls in.
//!
//! # Handles
//!
//! Fracture creates and destroys bodies inside a step, so a `*Body` obtained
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
//! hits one records it in its stats; see AGENTS.md invariant 4.
//!
//! # Queries
//!
//! `raycast`, `raycastAll`, `sweep`, `overlapAabb` and `overlapSphere` are
//! illegal inside a step phase and assert it; see AGENTS.md invariant 18.
//!
//! Thread safety: owned by one thread. A phase may hand parts of itself to
//! workers and joins them before it returns.
const std = @import("std");
const core = @import("core");
const voxel = @import("voxel");

const config = core.constants;
const math = core.math;
const profile = core.profile;
const Chunk = voxel.Chunk;

const Body = @import("../body/rigid_body.zig");
const Bvh = @import("../collision/broadphase/bvh.zig");
const Cache = @import("../collision/manifold/cache.zig");
const Contact = @import("../collision/narrowphase/contact.zig");
const island = @import("../dynamics/island.zig");
const manifold = @import("../collision/manifold/manifold.zig");
const index = @import("broadphase_index.zig");
const query = @import("queries.zig");

const Vec3 = math.Vec3;

const World = @This();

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

/// BVH over every body's world bounding box, shared by pair finding and the
/// query API. See `broadphase_index.zig` for when it is rebuilt.
bvh: Bvh = .{},

/// Whether `bvh` describes a world that has since changed. The next query
/// rebuilds it; the index phase rebuilds it unconditionally.
index_stale: bool = true,

/// Set while a step phase is running. Queries assert it is clear.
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
    try w.island_set.reserve(gpa);
    try w.bvh.reserve(gpa);
    try w.pool.addCapacity(gpa, config.budget.chunks);
    return w;
}

pub fn deinit(self: *World) void {
    var it = self.bodies.iterator();
    while (it.next()) |e| e.ptr.deinit(self.gpa);
    self.bodies.deinit(self.gpa);
    self.contact_list.deinit(self.gpa);
    self.manifolds.deinit(self.gpa);
    self.cache.deinit(self.gpa);
    self.island_set.deinit(self.gpa);
    self.bvh.deinit(self.gpa);
    self.pool.deinit(self.gpa);
    self.* = undefined;
}

/// Mark `bvh` as no longer describing the world.
pub const invalidateIndex = index.invalidate;

/// Nearest hit along `ray`. See `queries.zig`.
///
/// Rebuilds the broadphase tree first if the world changed since it was last
/// built. Illegal inside a step phase, and asserts it.
pub fn raycast(self: *World, ray: query.Ray, filter: query.Filter) ?query.Hit {
    self.readyForQuery();
    return query.raycast(&self.bodies, &self.bvh, ray, filter);
}

/// Every body along `ray`, nearest first, into `out`. See `queries.zig`.
pub fn raycastAll(
    self: *World,
    ray: query.Ray,
    filter: query.Filter,
    out: []query.Hit,
) query.Results(query.Hit) {
    self.readyForQuery();
    return query.raycastAll(&self.bodies, &self.bvh, ray, filter, out);
}

/// First time of impact of `shape` swept along `dir`. See `queries.zig`.
pub fn sweep(
    self: *World,
    shape: query.Shape,
    origin: Vec3,
    dir: Vec3,
    max_distance: f32,
    filter: query.Filter,
) ?query.Hit {
    self.readyForQuery();
    return query.sweep(&self.bodies, &self.bvh, shape, origin, dir, max_distance, filter);
}

/// Every body inside `box`, into `out`. See `queries.zig`.
pub fn overlapAabb(
    self: *World,
    box: Body.Aabb,
    filter: query.Filter,
    out: []query.Overlap,
) query.Results(query.Overlap) {
    self.readyForQuery();
    return query.overlapAabb(&self.bodies, &self.bvh, box, filter, out);
}

/// Every body inside the sphere at `center`, into `out`. See `queries.zig`.
pub fn overlapSphere(
    self: *World,
    center: Vec3,
    radius: f32,
    filter: query.Filter,
    out: []query.Overlap,
) query.Results(query.Overlap) {
    self.readyForQuery();
    return query.overlapSphere(&self.bodies, &self.bvh, center, radius, filter, out);
}

fn readyForQuery(self: *World) void {
    std.debug.assert(!self.in_step);
    index.ensure(self);
}

// -- the registry ------------------------------------------------------------

/// Create an empty body of the given kind and return its handle.
///
/// The body has no voxels; fill it with `Body.fillBox`, then `refresh` or a
/// step.
///
/// Errors: `error.OutOfMemory`.
pub fn addBody(self: *World, kind: Body.Kind) !Body.Id {
    const body = Body.init(&self.pool, kind);
    self.index_stale = true;
    return try self.bodies.add(self.gpa, body);
}

/// Resolve a handle, or null if the body is gone.
///
/// The pointer is valid until the next step or `addBody`.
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
pub fn unsettle(body: *Body) void {
    if (!body.settled) return;
    body.kind = .dynamic;
    body.recomputeMass();
    body.wake();
}

// -- test helpers ------------------------------------------------------------

const testing = std.testing;
const material = voxel.material;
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
    body.anchorSleepTest();
}

// -- tests -------------------------------------------------------------------

test "world init preallocates its budgets" {
    var w = try init(testing.allocator);
    defer w.deinit();

    try testing.expect(w.contact_list.capacity >= config.budget.contacts);
    try testing.expect(w.manifolds.items.capacity >= config.budget.manifolds);
    try testing.expect(w.manifolds.points.capacity >= config.budget.manifold_points);
    try testing.expectEqual(@as(u32, 0), w.bodies.count());
}

test "a removed body stops resolving and its slot may be recycled" {
    var w = try init(testing.allocator);
    defer w.deinit();

    const id = try testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 5, 0), material.concrete);
    try testing.expect(w.get(id) != null);

    w.removeBody(id);
    try testing.expect(w.get(id) == null);
    w.removeBody(id);
    try testing.expectEqual(@as(u32, 0), w.bodies.count());
}

test "bodyAt finds the body holding a point and nothing in open space" {
    var w = try init(testing.allocator);
    defer w.deinit();

    const id = try testAddBlock(&w, IVec3.init(3, 3, 3), Vec3.init(0, 5, 0), material.concrete);
    const inside = w.get(id).?.pos;

    try testing.expect(w.bodyAt(inside).?.eql(id));
    try testing.expect(w.bodyAt(inside.add(Vec3.init(0, 100, 0))) == null);
}

test "dynamicCount counts only dynamic bodies" {
    var w = try init(testing.allocator);
    defer w.deinit();

    _ = try w.addBody(.static);
    _ = try w.addBody(.dynamic);
    _ = try w.addBody(.dynamic);
    _ = try w.addBody(.kinematic);
    _ = try w.addBody(.sensor);

    try testing.expectEqual(@as(u32, 2), w.dynamicCount());
}

test "disturbing a region unsettles a settled neighbour and leaves an awake one" {
    var w = try init(testing.allocator);
    defer w.deinit();

    const target = try testAddBlock(&w, IVec3.init(5, 5, 5), Vec3.init(0, 5, 0), material.concrete);
    const settled = try testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 5, 0), material.concrete);
    w.get(settled).?.kind = .static;
    w.get(settled).?.settled = true;
    testForceAsleep(&w, target, true);

    const box = w.get(target).?.worldAabb().?;
    w.disturbOverlapping(box.expand(config.voxel_size), target);

    try testing.expectEqual(Body.Kind.dynamic, w.get(settled).?.kind);
    try testing.expect(!w.get(settled).?.settled);
    try testing.expect(!w.get(settled).?.asleep);
}
