//! A rigid voxel body: a sparse voxel grid plus the rigid-body state that moves
//! it.
//!
//! # Coordinate spaces
//!
//!   voxel   integer lattice coordinate, `IVec3`, unbounded and signed
//!   local   metres, same axes and origin as voxel space
//!   world   metres, global
//!
//! The transform between local and world is
//!
//!   world = rot * (local - com) + pos
//!
//! `pos` is the world position of the **centre of mass**, not of the voxel
//! origin, because a rigid body rotates about its centre of mass. `com` is where
//! that point sits in local space. Conversions: `localToWorld`, `worldToLocal`,
//! `voxelCenterWorld`, `worldToVoxel`.
//!
//! Because `com` moves when voxels are removed, `recomputeMass` also adjusts
//! `pos` so the remaining voxels stay where they are in the world.
//!
//! # Derived data
//!
//! `surface`, `bounds_cache` and the mass properties are all derived from the
//! voxels. Any code that edits voxels must set `dirty`; `refresh` rebuilds
//! everything and clears it. Reading derived data while `dirty` is set gives
//! stale answers, except `voxelBounds`, which falls back to a full scan.
//!
//! # Kinds
//!
//! A `.static` body is never integrated and has zero inverse mass and inertia,
//! so impulses applied to it are ignored. A `.dynamic` body is integrated and
//! solved. `World.collapse` promotes a static body to dynamic when it loses its
//! last anchor, unless `settled` says the body got there by settling. Debris
//! travels dynamic -> settled static -> dynamic again once it is disturbed; see
//! `settled` and `docs/architecture.md`.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("../config.zig");
const handles = @import("../core/handle.zig");
const math = @import("../math.zig");
const material = @import("material.zig");
const Chunk = @import("Chunk.zig");
const Grid = @import("Grid.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;
const Quat = math.Quat;
const Mat3 = math.Mat3;

const Body = @This();

/// Handle to a body, carrying a generation counter.
///
/// Everything outside `Map` refers to bodies by handle rather than pointer: the
/// collapse pass destroys and creates bodies mid-frame, and a handle to a
/// destroyed body resolves to null instead of dangling.
pub const Id = handles.Handle(Body);
/// The registry of live bodies. Owns them; `World` owns the registry.
pub const Map = handles.SlotMap(Body);

pub const Kind = enum {
    /// Never integrated. The world, and anything that is still holding itself up.
    static,
    /// Integrated and solved. What a collapse produces.
    dynamic,
};

grid: Grid,
kind: Kind,

/// World position of the centre of mass, in metres.
pos: Vec3 = .zero,
rot: Quat = .identity,
vel: Vec3 = .zero,
omega: Vec3 = .zero,

mass: f32 = 0,
inv_mass: f32 = 0,
/// Centre of mass in local space, in metres. Maintained by `recomputeMass`.
com: Vec3 = .zero,
/// Inverse inertia tensor about the centre of mass, in local space.
/// Zero for static bodies. Use `invInertiaWorld` for the world-space form.
inv_inertia_local: Mat3 = .zero,

asleep: bool = false,
sleep_timer: f32 = 0,
/// Seconds spent continuously asleep. Advanced by `updateSleep`, reset by
/// `wake`. `World`'s debris phase converts a body to static once this passes
/// `config.settle_time`.
settle_timer: f32 = 0,

/// Set when `World`'s debris phase turned this dynamic body back into static
/// geometry, rather than it having been static all along.
///
/// `World.collapse` promotes a static body to dynamic the moment it holds one
/// unanchored component, and `anchor_below` anchors nothing by default -- so
/// without this flag a settled body would be promoted straight back on the next
/// relabel and the whole conversion would look like a no-op. `collapse` refuses
/// to promote while it is set.
///
/// `wake` clears it, and `World.carveSphere` wakes every body it touches, so
/// shooting settled debris returns it to the ordinary collapse path with no
/// special case.
settled: bool = false,

/// Whether everything holding this body up, the last frame it was awake, was
/// static geometry or the ground plane -- and something was.
///
/// Maintained by `World`'s debris phase, which is the only place the answer is
/// available: contact generation skips a sleeping body, so once asleep a body
/// has no contacts left to inspect. A body resting on another *dynamic* body
/// must not settle, because the thing under it can still move. A body merely
/// touched from above or from the side by a dynamic body still counts as
/// supported.
rests_on_static: bool = false,

/// Voxels at or below this local lattice height count as anchored, meaning they
/// hold the body up. Read by `World.collapse` via `connectivity.BelowHeight`.
///
/// Defaults to `minInt`, which anchors nothing: an unpinned body falls as soon
/// as it is relabelled.
anchor_below: i32 = std.math.minInt(i32),

/// Set when voxels have changed and the derived data has not been rebuilt.
/// Cleared by `refresh`. Any code that edits this body's voxels must set it.
dirty: bool = true,
/// Solid voxels with at least one face exposed to air, in voxel coordinates.
///
/// Interior voxels can neither be seen nor touched, so contact generation and
/// meshing only need these. Rebuilt by `rebuildSurface`.
surface: std.ArrayList(IVec3) = .empty,
/// Cached result of `Grid.bounds`, valid while `dirty` is false.
///
/// `Grid.bounds` is O(chunks * rows), which is fine once per frame and ruinous
/// per ray. Read it through `voxelBounds`, never by calling `Grid.bounds`
/// directly in a loop; `profile`'s `grid_rows_scanned` counter exists to catch
/// that mistake.
bounds_cache: ?Grid.Bounds = null,

/// Create an empty body drawing chunks from `pool`, which must outlive it.
///
/// The body starts dirty with no voxels, no mass and an identity transform.
pub fn init(pool: *Chunk.Pool, kind: Kind) Body {
    return .{ .grid = Grid.init(pool), .kind = kind };
}

/// Release the voxel grid back to the pool and free the surface list.
pub fn deinit(self: *Body, gpa: std.mem.Allocator) void {
    self.grid.deinit(gpa);
    self.surface.deinit(gpa);
    self.* = undefined;
}

// -- coordinate spaces -------------------------------------------------------

/// Centre of voxel `v` in local space, in metres.
pub inline fn voxelCenter(v: IVec3) Vec3 {
    return Vec3.init(
        (@as(f32, @floatFromInt(v.x)) + 0.5) * config.voxel_size,
        (@as(f32, @floatFromInt(v.y)) + 0.5) * config.voxel_size,
        (@as(f32, @floatFromInt(v.z)) + 0.5) * config.voxel_size,
    );
}

pub inline fn localToWorld(self: *const Body, local: Vec3) Vec3 {
    return self.rot.rotate(local.sub(self.com)).add(self.pos);
}

pub inline fn worldToLocal(self: *const Body, world: Vec3) Vec3 {
    return self.rot.rotateInv(world.sub(self.pos)).add(self.com);
}

pub inline fn voxelCenterWorld(self: *const Body, v: IVec3) Vec3 {
    return self.localToWorld(voxelCenter(v));
}

/// Voxel coordinate containing world point `world`.
///
/// Floors rather than truncating, so it is correct for negative coordinates.
/// Inverse of `voxelCenterWorld` up to the voxel it lands in.
pub inline fn worldToVoxel(self: *const Body, world: Vec3) IVec3 {
    return self.worldToLocal(world).scale(1.0 / config.voxel_size).floorToI();
}

/// Rotate a world-space direction into local space. Ignores translation, so
/// pass directions here and points to `worldToLocal`.
pub inline fn dirToLocal(self: *const Body, dir: Vec3) Vec3 {
    return self.rot.rotateInv(dir);
}

// -- mass properties ---------------------------------------------------------

/// Recompute mass, centre of mass and inertia tensor from the voxels.
///
/// Each voxel contributes its material density times the voxel volume. Its
/// inertia contribution is `m * ((r.r) * I - r (x) r) + m * s^2/6 * I`, where
/// `r` is the offset from the centre of mass and `s` is `config.voxel_size`:
/// the parallel-axis term plus the voxel's own box inertia.
///
/// Also adjusts `pos` by the change in `com`, so every remaining voxel keeps its
/// world position. Without that, removing voxels would teleport the body.
///
/// Static bodies get a valid `mass` and `com` but zero `inv_mass` and
/// `inv_inertia_local`, so impulses do not move them.
///
/// A body whose inertia tensor is singular (a single voxel, or a collinear
/// sliver) falls back to the inertia of an equivalent sphere rather than
/// producing infinities.
///
/// Complexity: two passes over the solid voxels.
pub fn recomputeMass(self: *Body) void {
    const vol = config.voxelVolume();
    var total: f32 = 0;
    var weighted: Vec3 = .zero;

    var it = self.grid.solidIterator();
    while (it.next()) |item| {
        const m = material.physical.density(item.mat) * vol;
        if (m <= 0) continue;
        total += m;
        weighted = weighted.add(voxelCenter(item.coord).scale(m));
    }

    const old_com = self.com;
    if (total <= 0) {
        self.mass = 0;
        self.inv_mass = 0;
        self.inv_inertia_local = .zero;
        return;
    }

    const new_com = weighted.scale(1.0 / total);
    self.pos = self.pos.add(self.rot.rotate(new_com.sub(old_com)));
    self.com = new_com;
    self.mass = total;

    if (self.kind == .static) {
        self.inv_mass = 0;
        self.inv_inertia_local = .zero;
        return;
    }
    self.inv_mass = 1.0 / total;

    const self_term = config.voxel_size * config.voxel_size / 6.0;
    var inertia: Mat3 = .zero;
    var it2 = self.grid.solidIterator();
    while (it2.next()) |item| {
        const m = material.physical.density(item.mat) * vol;
        if (m <= 0) continue;
        const r = voxelCenter(item.coord).sub(new_com);
        const rr = r.lenSq();
        inertia.m[0] += m * (rr - r.x * r.x + self_term);
        inertia.m[1] += m * (-r.x * r.y);
        inertia.m[2] += m * (-r.x * r.z);
        inertia.m[3] += m * (-r.y * r.x);
        inertia.m[4] += m * (rr - r.y * r.y + self_term);
        inertia.m[5] += m * (-r.y * r.z);
        inertia.m[6] += m * (-r.z * r.x);
        inertia.m[7] += m * (-r.z * r.y);
        inertia.m[8] += m * (rr - r.z * r.z + self_term);
    }

    self.inv_inertia_local = inertia.inverse() orelse blk: {
        const i = 0.4 * total * config.voxel_size * config.voxel_size;
        break :blk Mat3.diagonal(Vec3.splat(1.0 / i));
    };
}

/// Inverse inertia tensor in world space: `R * I_local^-1 * R^T`.
///
/// Zero for static bodies. Recomputed on each call, which involves two 3x3
/// multiplies; hoist it out of inner loops.
pub fn invInertiaWorld(self: *const Body) Mat3 {
    if (self.kind == .static) return .zero;
    const r = Mat3.fromQuat(self.rot);
    return r.mul(self.inv_inertia_local).mul(r.transpose());
}

// -- dynamics ----------------------------------------------------------------

/// Velocity of the material point currently at world position `world`, in m/s.
///
/// Includes the angular contribution. Always zero for static bodies.
pub fn velocityAt(self: *const Body, world: Vec3) Vec3 {
    if (self.kind == .static) return .zero;
    return self.vel.add(self.omega.cross(world.sub(self.pos)));
}

/// Apply an impulse at a world-space point.
///
///   impulse: N.s in world space
///   world:   application point in world metres
///
/// Changes both linear and angular velocity. No-op on static bodies and on any
/// body with zero inverse mass.
pub fn applyImpulse(self: *Body, impulse: Vec3, world: Vec3) void {
    if (self.kind == .static or self.inv_mass == 0) return;
    self.vel = self.vel.add(impulse.scale(self.inv_mass));
    const r = world.sub(self.pos);
    self.omega = self.omega.add(self.invInertiaWorld().mulVec(r.cross(impulse)));
}

/// Add an angular impulse in world space, in kg m^2/s.
///
/// Changes `omega` only. A static body has zero inverse inertia, so this is a
/// no-op on one.
pub fn applyAngularImpulse(self: *Body, angular: Vec3) void {
    self.omega = self.omega.add(self.invInertiaWorld().mulVec(angular));
}

/// Clear the sleep state and restart both timers, and forget that the body was
/// ever settled.
///
/// Call after anything that should make a settled body reconsider: an edit, an
/// impulse, or a neighbouring body being removed. Clearing `settled` is what
/// lets `World.collapse` promote settled debris back to dynamic once it is
/// disturbed.
pub fn wake(self: *Body) void {
    self.asleep = false;
    self.sleep_timer = 0;
    self.settle_timer = 0;
    self.settled = false;
}

/// Advance the sleep timer by `dt` seconds and return whether the body is now
/// asleep.
///
/// A body must stay below `config.sleep_linear` and `config.sleep_angular` for
/// `config.sleep_time` continuously; any faster motion resets the timer. On
/// falling asleep, velocities are zeroed so residual drift cannot accumulate.
///
/// While asleep it also advances `settle_timer`, which is what `World`'s debris
/// phase measures `config.settle_time` against.
///
/// Static bodies always report asleep.
pub fn updateSleep(self: *Body, dt: f32) bool {
    if (self.kind == .static) return true;
    const still = self.vel.len() < config.sleep_linear and
        self.omega.len() < config.sleep_angular;
    if (!still) {
        self.sleep_timer = 0;
        self.settle_timer = 0;
        self.asleep = false;
        return false;
    }
    self.sleep_timer += dt;
    if (self.sleep_timer >= config.sleep_time) {
        self.asleep = true;
        self.vel = .zero;
        self.omega = .zero;
    }
    if (self.asleep) self.settle_timer += dt;
    return self.asleep;
}

// -- geometry ----------------------------------------------------------------

/// World-space axis-aligned bounding box, in metres.
pub const Aabb = struct {
    min: Vec3,
    max: Vec3,

    /// Whether the two boxes share any point. Touching faces count as
    /// overlapping.
    pub fn overlaps(a: Aabb, b: Aabb) bool {
        return a.min.x <= b.max.x and a.max.x >= b.min.x and
            a.min.y <= b.max.y and a.max.y >= b.min.y and
            a.min.z <= b.max.z and a.max.z >= b.min.z;
    }

    /// The box grown by `m` metres on every side. A negative `m` shrinks it,
    /// and past half the extent inverts it.
    pub fn expand(a: Aabb, m: f32) Aabb {
        return .{ .min = a.min.sub(Vec3.splat(m)), .max = a.max.add(Vec3.splat(m)) };
    }
};

/// Voxel-space bounds of the solid voxels, or null when the body is empty.
///
/// Returns the cached value when `dirty` is false, which is O(1). While dirty it
/// falls back to `Grid.bounds`, which is O(chunks * rows) -- so a caller in a
/// hot loop should ensure the body has been refreshed first.
pub fn voxelBounds(self: *const Body) ?Grid.Bounds {
    if (!self.dirty) {
        if (self.bounds_cache) |b| return b;
    }
    return self.grid.bounds();
}

/// World-space bounding box, or null when the body is empty.
///
/// Computed from the eight corners of the local voxel bounds, so it is
/// conservative but loose for a rotated body. Suitable for broadphase rejection,
/// not for measurement.
pub fn worldAabb(self: *const Body) ?Aabb {
    const b = self.voxelBounds() orelse return null;
    const lo = Vec3.init(
        @as(f32, @floatFromInt(b.min.x)) * config.voxel_size,
        @as(f32, @floatFromInt(b.min.y)) * config.voxel_size,
        @as(f32, @floatFromInt(b.min.z)) * config.voxel_size,
    );
    const hi = Vec3.init(
        @as(f32, @floatFromInt(b.max.x + 1)) * config.voxel_size,
        @as(f32, @floatFromInt(b.max.y + 1)) * config.voxel_size,
        @as(f32, @floatFromInt(b.max.z + 1)) * config.voxel_size,
    );

    var out_min = Vec3.splat(std.math.floatMax(f32));
    var out_max = Vec3.splat(-std.math.floatMax(f32));
    for (0..8) |i| {
        const corner = Vec3.init(
            if (i & 1 != 0) hi.x else lo.x,
            if (i & 2 != 0) hi.y else lo.y,
            if (i & 4 != 0) hi.z else lo.z,
        );
        const w = self.localToWorld(corner);
        out_min = Vec3.init(@min(out_min.x, w.x), @min(out_min.y, w.y), @min(out_min.z, w.z));
        out_max = Vec3.init(@max(out_max.x, w.x), @max(out_max.y, w.y), @max(out_max.z, w.z));
    }
    return .{ .min = out_min, .max = out_max };
}

/// The six face-adjacent voxel offsets, ordered -x, +x, -y, +y, -z, +z.
///
/// The order is load-bearing: `mesh/greedy.zig` and `physics/contacts.zig` both
/// index it to identify a face, so entries must not be reordered.
pub const neighbours = [6]IVec3{
    IVec3.init(-1, 0, 0),
    IVec3.init(1, 0, 0),
    IVec3.init(0, -1, 0),
    IVec3.init(0, 1, 0),
    IVec3.init(0, 0, -1),
    IVec3.init(0, 0, 1),
};

/// Rebuild `surface` from the voxels.
///
/// Retains the list's capacity, so steady-state rebuilds do not allocate.
///
/// Errors: `error.OutOfMemory`.
///
/// Complexity: O(solid voxels * 6) occupancy queries.
pub fn rebuildSurface(self: *Body, gpa: std.mem.Allocator) !void {
    self.surface.clearRetainingCapacity();
    var it = self.grid.solidIterator();
    while (it.next()) |item| {
        for (neighbours) |n| {
            if (!self.grid.isSolid(item.coord.add(n))) {
                try self.surface.append(gpa, item.coord);
                break;
            }
        }
    }
}

/// Rebuild every derived view of the voxels and clear `dirty`.
///
/// Returns immediately when not dirty, so calling it every frame for every body
/// is cheap. Rebuilds each chunk's mip summary, the bounds cache, the mass
/// properties and the surface list, in that order.
///
/// Errors: `error.OutOfMemory`. On failure `dirty` stays set.
pub fn refresh(self: *Body, gpa: std.mem.Allocator) !void {
    if (!self.dirty) return;
    var it = self.grid.chunks.valueIterator();
    while (it.next()) |chunk| chunk.*.rebuildMip();
    self.bounds_cache = self.grid.bounds();
    self.recomputeMass();
    try self.rebuildSurface(gpa);
    self.dirty = false;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

fn makeCube(gpa: std.mem.Allocator, body: *Body, n: i32, mat: u8) !void {
    var z: i32 = 0;
    while (z < n) : (z += 1) {
        var y: i32 = 0;
        while (y < n) : (y += 1) {
            var x: i32 = 0;
            while (x < n) : (x += 1) {
                _ = try body.grid.set(gpa, IVec3.init(x, y, z), mat);
            }
        }
    }
}

test "mass and centre of mass of a cube" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(testing.allocator);

    try makeCube(testing.allocator, &b, 4, material.concrete);
    b.recomputeMass();

    const expected_mass = 64.0 * material.physical.density(material.concrete) * config.voxelVolume();
    try testing.expectApproxEqRel(expected_mass, b.mass, 1e-5);

    const c = 2.0 * config.voxel_size;
    try testing.expect(b.com.eqlApprox(Vec3.init(c, c, c), 1e-6));
    try testing.expect(b.inv_mass > 0);
}

test "recomputing mass keeps voxels in place in the world" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(testing.allocator);

    try makeCube(testing.allocator, &b, 6, material.concrete);
    b.rot = Quat.fromAxisAngle(Vec3.init(0.4, 1, -0.2), 0.9);
    b.recomputeMass();

    const probe = IVec3.init(0, 0, 0);
    const before = b.voxelCenterWorld(probe);

    var z: i32 = 3;
    while (z < 6) : (z += 1) {
        var y: i32 = 3;
        while (y < 6) : (y += 1) {
            var x: i32 = 3;
            while (x < 6) : (x += 1) {
                _ = b.grid.clear(IVec3.init(x, y, z));
            }
        }
    }
    b.recomputeMass();

    const after = b.voxelCenterWorld(probe);
    try testing.expect(before.eqlApprox(after, 1e-4));
}

test "static bodies have zero inverse mass and inertia" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .static);
    defer b.deinit(testing.allocator);

    try makeCube(testing.allocator, &b, 3, material.concrete);
    b.recomputeMass();

    try testing.expect(b.mass > 0);
    try testing.expectEqual(@as(f32, 0), b.inv_mass);
    try testing.expect(b.velocityAt(Vec3.init(1, 2, 3)).eqlApprox(Vec3.zero, 0));

    b.applyImpulse(Vec3.init(100, 100, 100), Vec3.zero);
    try testing.expect(b.vel.eqlApprox(Vec3.zero, 0));
}

test "single voxel body still gets a usable inertia" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(testing.allocator);

    _ = try b.grid.set(testing.allocator, IVec3.zero, material.concrete);
    b.recomputeMass();

    const inv = b.inv_inertia_local;
    try testing.expect(std.math.isFinite(inv.m[0]));
    try testing.expect(inv.m[0] > 0);
}

test "world to voxel round trips including negatives" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(testing.allocator);

    try makeCube(testing.allocator, &b, 3, material.concrete);
    b.pos = Vec3.init(-7.25, 3.5, 12.75);
    b.rot = Quat.fromAxisAngle(Vec3.init(0, 1, 0), 0.3);
    b.recomputeMass();

    for ([_]IVec3{
        IVec3.init(0, 0, 0),
        IVec3.init(2, 1, 2),
        IVec3.init(-5, -9, -1),
    }) |v| {
        const w = b.voxelCenterWorld(v);
        try testing.expect(b.worldToVoxel(w).eql(v));
    }
}

test "surface excludes fully enclosed voxels" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(testing.allocator);

    try makeCube(testing.allocator, &b, 3, material.concrete);
    try b.rebuildSurface(testing.allocator);
    try testing.expectEqual(@as(usize, 26), b.surface.items.len);

    for (b.surface.items) |v| {
        try testing.expect(!v.eql(IVec3.init(1, 1, 1)));
    }
}

test "sleep engages only after the body settles" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(testing.allocator);

    b.vel = Vec3.init(0, -5, 0);
    try testing.expect(!b.updateSleep(config.dt));

    b.vel = .zero;
    var t: f32 = 0;
    while (t < config.sleep_time - config.dt) : (t += config.dt) {
        try testing.expect(!b.updateSleep(config.dt));
    }
    _ = b.updateSleep(config.dt);
    try testing.expect(b.asleep);

    b.wake();
    try testing.expect(!b.asleep);
}
