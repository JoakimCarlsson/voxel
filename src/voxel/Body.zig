//! A rigid voxel body: one sparse grid plus the rigid-body state that moves it.
//!
//! Coordinate spaces, since every bug in this engine will start here:
//!
//!   voxel     integer lattice coordinate, `IVec3`
//!   local     metres, same axes as voxel space, origin at voxel origin
//!   world     metres, global
//!
//! `pos` is the world position of the *centre of mass*, not of the voxel
//! origin, because rigid bodies rotate about their centre of mass. `com` is
//! where that centre of mass sits in local space, so:
//!
//!   world = rot * (local - com) + pos
//!
//! Destruction moves the centre of mass, so `recomputeMass` also corrects `pos`
//! to keep every remaining voxel exactly where it was in the world.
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

/// Generational handle to a body. Everything outside `Body.Map` refers to
/// bodies this way, because collapse deletes and creates bodies mid-frame.
pub const Id = handles.Handle(Body);
/// The registry of live bodies.
pub const Map = handles.SlotMap(Body);

pub const Kind = enum {
    /// Never integrated. The world, and anything that is still holding itself up.
    static,
    /// Integrated and solved. What a collapse produces.
    dynamic,
};

grid: Grid,
kind: Kind,

/// World position of the centre of mass.
pos: Vec3 = .zero,
rot: Quat = .identity,
vel: Vec3 = .zero,
omega: Vec3 = .zero,

mass: f32 = 0,
inv_mass: f32 = 0,
/// Centre of mass in local metres.
com: Vec3 = .zero,
/// Inverse inertia tensor in local space. Zero for static bodies.
inv_inertia_local: Mat3 = .zero,

asleep: bool = false,
sleep_timer: f32 = 0,

/// Voxels at or below this local lattice height count as anchored: they are
/// what holds a static body up. The default anchors nothing, so any body that
/// is not explicitly pinned to something will fall once it is cut free.
anchor_below: i32 = std.math.minInt(i32),

/// Occupancy changed since `surface` and the mass properties were rebuilt.
dirty: bool = true,
/// Solid voxels with at least one exposed face. The only voxels that can
/// generate a contact or a triangle, so both the solver and the mesher want it.
surface: std.ArrayList(IVec3) = .empty,
/// Cached voxel-space bounds, rebuilt with the rest of the derived data.
///
/// `Grid.bounds` walks every chunk's occupancy bitset. That is cheap once per
/// frame and ruinous per ray, and the raymarcher needs the bounds of every body
/// for every ray. Measured: 4096 rows scanned per ray, 581 M per frame, which
/// was 99% of frame time. `profile` counts it as `grid_rows_scanned` so the
/// regression is visible if anything starts calling the uncached path again.
bounds_cache: ?Grid.Bounds = null,

pub fn init(pool: *Chunk.Pool, kind: Kind) Body {
    return .{ .grid = Grid.init(pool), .kind = kind };
}

pub fn deinit(self: *Body, gpa: std.mem.Allocator) void {
    self.grid.deinit(gpa);
    self.surface.deinit(gpa);
    self.* = undefined;
}

// -- coordinate spaces -------------------------------------------------------

/// Centre of a voxel, in local metres.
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

/// Voxel containing a world point. The floor is what makes this exact at
/// negative coordinates, which is where naive truncation goes wrong.
pub inline fn worldToVoxel(self: *const Body, world: Vec3) IVec3 {
    return self.worldToLocal(world).scale(1.0 / config.voxel_size).floorToI();
}

/// Rotate a world-space direction into local space.
pub inline fn dirToLocal(self: *const Body, dir: Vec3) Vec3 {
    return self.rot.rotateInv(dir);
}

// -- mass properties ---------------------------------------------------------

/// Recompute mass, centre of mass and inertia from the voxels, and shift `pos`
/// so the body does not visibly jump when its centre of mass moves.
///
/// Static bodies still get a centre of mass (the solver needs the space
/// conversion) but keep zero inverse mass and inertia.
pub fn recomputeMass(self: *Body) void {
    const vol = config.voxelVolume();
    var total: f32 = 0;
    var weighted: Vec3 = .zero;

    var it = self.grid.solidIterator();
    while (it.next()) |item| {
        const m = material.density(item.mat) * vol;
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
    // Keep the voxels where they were in the world.
    self.pos = self.pos.add(self.rot.rotate(new_com.sub(old_com)));
    self.com = new_com;
    self.mass = total;

    if (self.kind == .static) {
        self.inv_mass = 0;
        self.inv_inertia_local = .zero;
        return;
    }
    self.inv_mass = 1.0 / total;

    // Inertia about the centre of mass: each voxel is a cube of side
    // `voxel_size`, so it contributes its own box inertia plus the parallel
    // axis term. Treating voxels as point masses instead makes small fragments
    // spin far too freely.
    const self_term = config.voxel_size * config.voxel_size / 6.0;
    var inertia: Mat3 = .zero;
    var it2 = self.grid.solidIterator();
    while (it2.next()) |item| {
        const m = material.density(item.mat) * vol;
        if (m <= 0) continue;
        const r = voxelCenter(item.coord).sub(new_com);
        const rr = r.lenSq();
        // m * ((r.r) * I - r (x) r) + m * s^2/6 * I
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
        // Degenerate (a single voxel, or a perfectly collinear sliver). Fall
        // back to a sphere of equivalent mass rather than refusing to simulate.
        const i = 0.4 * total * config.voxel_size * config.voxel_size;
        break :blk Mat3.diagonal(Vec3.splat(1.0 / i));
    };
}

/// Inverse inertia in world space: R * I_local^-1 * R^T.
pub fn invInertiaWorld(self: *const Body) Mat3 {
    if (self.kind == .static) return .zero;
    const r = Mat3.fromQuat(self.rot);
    return r.mul(self.inv_inertia_local).mul(r.transpose());
}

// -- dynamics ----------------------------------------------------------------

/// Velocity of the material point currently at `world`.
pub fn velocityAt(self: *const Body, world: Vec3) Vec3 {
    if (self.kind == .static) return .zero;
    return self.vel.add(self.omega.cross(world.sub(self.pos)));
}

pub fn applyImpulse(self: *Body, impulse: Vec3, world: Vec3) void {
    if (self.kind == .static or self.inv_mass == 0) return;
    self.vel = self.vel.add(impulse.scale(self.inv_mass));
    const r = world.sub(self.pos);
    self.omega = self.omega.add(self.invInertiaWorld().mulVec(r.cross(impulse)));
}

pub fn wake(self: *Body) void {
    self.asleep = false;
    self.sleep_timer = 0;
}

/// Advance sleep bookkeeping. Returns true once the body is asleep.
pub fn updateSleep(self: *Body, dt: f32) bool {
    if (self.kind == .static) return true;
    const still = self.vel.len() < config.sleep_linear and
        self.omega.len() < config.sleep_angular;
    if (!still) {
        self.sleep_timer = 0;
        self.asleep = false;
        return false;
    }
    self.sleep_timer += dt;
    if (self.sleep_timer >= config.sleep_time) {
        self.asleep = true;
        self.vel = .zero;
        self.omega = .zero;
    }
    return self.asleep;
}

// -- geometry ----------------------------------------------------------------

pub const Aabb = struct {
    min: Vec3,
    max: Vec3,

    pub fn overlaps(a: Aabb, b: Aabb) bool {
        return a.min.x <= b.max.x and a.max.x >= b.min.x and
            a.min.y <= b.max.y and a.max.y >= b.min.y and
            a.min.z <= b.max.z and a.max.z >= b.min.z;
    }

    pub fn expand(a: Aabb, m: f32) Aabb {
        return .{ .min = a.min.sub(Vec3.splat(m)), .max = a.max.add(Vec3.splat(m)) };
    }
};

/// Voxel-space bounds, from the cache when it is valid.
///
/// Falls back to a full scan only when the body has been edited and not yet
/// refreshed, which happens between a carve and the next `World.step`.
pub fn voxelBounds(self: *const Body) ?Grid.Bounds {
    if (!self.dirty) {
        if (self.bounds_cache) |b| return b;
    }
    return self.grid.bounds();
}

/// World AABB, from the eight corners of the local voxel bounds. Loose under
/// rotation, which is fine: it only has to be conservative for broadphase.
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

/// The six axis-aligned neighbour offsets, in the order the mesher uses.
pub const neighbours = [6]IVec3{
    IVec3.init(-1, 0, 0),
    IVec3.init(1, 0, 0),
    IVec3.init(0, -1, 0),
    IVec3.init(0, 1, 0),
    IVec3.init(0, 0, -1),
    IVec3.init(0, 0, 1),
};

/// Rebuild the surface voxel list. Everything with at least one exposed face.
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

/// Rebuild everything derived from the voxels. Call after any destructive edit.
pub fn refresh(self: *Body, gpa: std.mem.Allocator) !void {
    if (!self.dirty) return;
    // Carving only ever marks mip blocks occupied, so an exact rebuild here is
    // what lets emptied blocks be skipped again by the raymarcher.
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

    const expected_mass = 64.0 * material.density(material.concrete) * config.voxelVolume();
    try testing.expectApproxEqRel(expected_mass, b.mass, 1e-5);

    // Centre of a 4-voxel cube sits at 2 voxels along each axis.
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

    // A voxel that will survive the edit.
    const probe = IVec3.init(0, 0, 0);
    const before = b.voxelCenterWorld(probe);

    // Remove a lopsided chunk, which moves the centre of mass a long way.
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

    // Impulses on static bodies are ignored rather than moving the world.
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

    // A single cube has a genuine diagonal inertia, so this must not be the
    // degenerate fallback path producing infinities.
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

    // 3x3x3 cube: 26 shell voxels, exactly one interior voxel.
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
    // One more tick crosses the threshold.
    _ = b.updateSleep(config.dt);
    try testing.expect(b.asleep);

    b.wake();
    try testing.expect(!b.asleep);
}
