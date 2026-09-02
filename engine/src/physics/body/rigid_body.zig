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
//! last anchor, unless `settled` is set. A `.kinematic` body is moved by code
//! and a `.sensor` body only reports overlap; see `Kind`.
//!
//! Only a `.dynamic` body has non-zero inverse mass, so `applyImpulse` and the
//! solver move nothing else.
//!
//! # Queries
//!
//! `layer` is the bit set `physics/world/` matches a query's mask against.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("core").constants;
const handles = @import("core").containers;
const math = @import("core").math;
const material = @import("voxel").material;
const Chunk = @import("voxel").Chunk;
const edit = @import("voxel").edit;
const mass_mod = @import("../mass/mass.zig");
const surface_mod = @import("geometry").surface;
const Grid = @import("voxel").Grid;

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
    /// Moved by code, never by the solver: `World.step` integrates it from
    /// `vel` and `omega` once per frame and nothing else writes its transform.
    ///
    /// Infinite mass, so it pushes dynamic bodies and is not pushed back. It
    /// never sleeps, never settles, and `World.collapse` never relabels it.
    kinematic,
    /// Reports overlap and nothing else.
    ///
    /// Excluded from contact generation, so it never enters an island, never
    /// receives or transmits an impulse, and cannot hold a body up. `World.step`
    /// lists what overlaps it in `World.sensor_events`.
    sensor,
};

grid: Grid,
kind: Kind,

/// Bit set this body belongs to, for query filtering.
///
/// A query matches when `layer & filter.mask` is non-zero, so the default of
/// bit 0 is hit by the default mask and by any mask that includes bit 0. The
/// engine never reads it for anything else; the meaning of each bit is the
/// game's. See `physics/world/`.
layer: u32 = 1,

/// Whether the raymarcher packs this body's voxels into the scene.
///
/// A hidden body still collides, is still found by every query and is still
/// drawn by the debug overlay; only `renderer/render_world.zig` skips it. Set
/// it on a first-person character proxy, whose eye sits inside its own voxels
/// and would otherwise see nothing but the material it is made of.
hidden: bool = false,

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
/// World position of the centre of mass when the sleep test was last anchored,
/// which is what `sleepDrift` measures translation against.
sleep_origin: Vec3 = .zero,
/// Orientation when the sleep test was last anchored, which is what
/// `sleepDrift` measures rotation against.
sleep_rot: Quat = .identity,
/// Seconds spent continuously asleep, advanced by `updateSleep` and reset by
/// `wake`. `World`'s debris phase converts a body to static once it passes
/// `config.settle_time`.
settle_timer: f32 = 0,

/// Set when `World`'s debris phase turned this dynamic body back into static
/// geometry, rather than it having been static all along.
///
/// `World.collapse` refuses to promote such a body to dynamic while it is set.
/// `wake` clears it.
settled: bool = false,

/// Whether everything holding this body up, the last frame it was awake, was
/// static geometry or the ground plane -- and something was.
///
/// Maintained by `World`'s debris phase, which reads it back to decide whether
/// this body may settle. Contacts against a dynamic body count only where they
/// hold this one up, not where they merely touch it.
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
/// Distance from the centre of mass to the furthest corner of the voxel
/// bounds, in metres. Zero for an empty body.
///
/// Derived: rebuilt by `refresh`, and read by `sleepDrift` to turn a rotation
/// into the distance the outermost voxel travelled.
radius: f32 = 0,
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

// -- voxel edits -------------------------------------------------------------

/// Fill an inclusive box of this body's voxel coordinates with one material.
///
/// Returns the number of voxels whose occupancy changed, and sets `dirty` if
/// that is non-zero. Errors: `error.OutOfMemory`, possibly after a partial
/// fill. See `voxel/edit.zig`.
pub fn fillBox(self: *Body, gpa: std.mem.Allocator, lo: IVec3, hi: IVec3, mat: u8) !u32 {
    const added = try edit.fillBox(gpa, &self.grid, lo, hi, mat);
    if (added > 0) self.dirty = true;
    return added;
}

/// Fill a box and clear its interior, leaving a shell `thickness` voxels thick.
///
/// Returns the net number of voxels added, and sets `dirty` if that is
/// non-zero. Errors: `error.OutOfMemory`.
pub fn fillBoxShell(
    self: *Body,
    gpa: std.mem.Allocator,
    lo: IVec3,
    hi: IVec3,
    thickness: i32,
    mat: u8,
) !u32 {
    const added = try edit.fillBoxShell(gpa, &self.grid, lo, hi, thickness, mat);
    if (added > 0) self.dirty = true;
    return added;
}

/// Set every voxel whose centre lies inside a local-space sphere to one
/// material.
///
/// Returns the number of voxels whose occupancy changed, and sets `dirty` if
/// that is non-zero. Errors: `error.OutOfMemory`, possibly after a partial
/// fill. See `voxel/edit.zig`.
pub fn fillSphere(self: *Body, gpa: std.mem.Allocator, center: Vec3, radius: f32, mat: u8) !u32 {
    const added = try edit.fillSphere(gpa, &self.grid, center, radius, mat);
    if (added > 0) self.dirty = true;
    return added;
}

/// Remove every voxel whose centre lies inside a sphere given in this body's
/// local space.
///
/// Returns the number of voxels removed, and sets `dirty` if that is non-zero.
/// Never allocates.
pub fn carveSphereLocal(self: *Body, center: Vec3, radius: f32) u32 {
    const removed = edit.carveSphere(&self.grid, center, radius);
    if (removed > 0) self.dirty = true;
    return removed;
}

// -- coordinate spaces -------------------------------------------------------

/// Centre of voxel `v` in local space, in metres.
pub inline fn voxelCenter(v: IVec3) Vec3 {
    return edit.voxelCenter(v);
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
/// world position. Without that, removing voxels would teleport the body. The
/// sleep test's anchor moves with it, because the material did not move and the
/// drift test must not claim it did.
///
/// Every kind but `.dynamic` gets a valid `mass` and `com` but zero `inv_mass`
/// and `inv_inertia_local`, so impulses do not move them.
///
/// A body whose inertia tensor is singular (a single voxel, or a collinear
/// sliver) falls back to the inertia of an equivalent sphere rather than
/// producing infinities.
///
/// Complexity: two passes over the solid voxels.
pub fn recomputeMass(self: *Body) void {
    const props = mass_mod.fromGrid(&self.grid, self.kind == .dynamic);
    const shift = self.rot.rotate(props.com.sub(self.com));
    self.pos = self.pos.add(shift);
    self.sleep_origin = self.sleep_origin.add(shift);
    self.mass = props.mass;
    self.inv_mass = props.inv_mass;
    self.com = props.com;
    self.inv_inertia_local = props.inv_inertia_local;
}

/// Inverse inertia tensor in world space: `R * I_local^-1 * R^T`.
///
/// Zero for every kind but `.dynamic`. Recomputed on each call, which involves
/// two 3x3 multiplies; hoist it out of inner loops. `applyImpulseWith` and
/// `physics/constraints/` take one already computed for exactly that reason.
pub fn invInertiaWorld(self: *const Body) Mat3 {
    return mass_mod.invInertiaWorld(self.inv_inertia_local, self.rot);
}

// -- dynamics ----------------------------------------------------------------

/// Velocity of the material point currently at world position `world`, in m/s.
///
/// Includes the angular contribution. Zero for a `.static` or `.sensor` body,
/// neither of which moves. A `.kinematic` body reports the velocity code set on
/// it, which is what a contact against it has to resist.
pub fn velocityAt(self: *const Body, world: Vec3) Vec3 {
    if (self.kind == .static or self.kind == .sensor) return .zero;
    return self.vel.add(self.omega.cross(world.sub(self.pos)));
}

/// Apply an impulse at a world-space point.
///
///   impulse: N.s in world space
///   world:   application point in world metres
///
/// Changes both linear and angular velocity. No-op on anything but a `.dynamic`
/// body, and on any body with zero inverse mass.
pub fn applyImpulse(self: *Body, impulse: Vec3, world: Vec3) void {
    self.applyImpulseWith(impulse, world, self.invInertiaWorld());
}

/// `applyImpulse` with the world inverse inertia supplied rather than derived.
///
/// The tensor is a pure function of `rot`, which no solver pass changes, so the
/// solver derives it once per contact and hands it to every impulse that
/// contact applies. Passing a tensor that does not match `rot` silently
/// simulates a different body.
pub fn applyImpulseWith(self: *Body, impulse: Vec3, world: Vec3, inv_inertia: Mat3) void {
    if (self.kind != .dynamic or self.inv_mass == 0) return;
    self.vel = self.vel.add(impulse.scale(self.inv_mass));
    const r = world.sub(self.pos);
    self.omega = self.omega.add(inv_inertia.mulVec(r.cross(impulse)));
}

/// Add an angular impulse in world space, in kg m^2/s.
///
/// Changes `omega` only. A static body has zero inverse inertia, so this is a
/// no-op on one.
pub fn applyAngularImpulse(self: *Body, angular: Vec3) void {
    self.applyAngularImpulseWith(angular, self.invInertiaWorld());
}

/// `applyAngularImpulse` with the world inverse inertia supplied rather than
/// derived. See `applyImpulseWith`.
pub fn applyAngularImpulseWith(self: *Body, angular: Vec3, inv_inertia: Mat3) void {
    self.omega = self.omega.add(inv_inertia.mulVec(angular));
}

/// Clear the sleep state, restart `sleep_timer` and `settle_timer`, and clear
/// `settled`.
///
/// Call after anything that should make a settled body reconsider: an edit, an
/// impulse, or a neighbouring body being removed.
pub fn wake(self: *Body) void {
    self.restartSleepTest();
    self.settled = false;
}

/// Anchor the drift test at the current pose, leaving the timers alone.
///
/// `wake` and `updateSleep` do this themselves. Code that moves a body without
/// the solver having moved it -- a test fixture, or anything that teleports one
/// -- must call this, or the next sleep check reads the move as drift and wakes
/// the body. `recomputeMass` needs no such call: it shifts the anchor by the
/// same amount it shifts `pos`.
pub fn anchorSleepTest(self: *Body) void {
    self.sleep_origin = self.pos;
    self.sleep_rot = self.rot;
}

/// Start the sleep test again from the current pose.
///
/// Clears `asleep` and both timers and re-anchors the drift test, so the body
/// has to hold still all over again from here.
fn restartSleepTest(self: *Body) void {
    self.asleep = false;
    self.sleep_timer = 0;
    self.settle_timer = 0;
    self.anchorSleepTest();
}

/// Furthest distance any point of this body can have moved since the sleep test
/// was last anchored, in metres.
///
/// The translation of the centre of mass plus the arc the outermost voxel sweeps
/// through, which bounds every point's displacement from above. Rotation counts
/// through `radius`, so a body spinning in place is not mistaken for a still
/// one.
pub fn sleepDrift(self: *const Body) f32 {
    return self.pos.sub(self.sleep_origin).len() + self.rot.angleTo(self.sleep_rot) * self.radius;
}

/// Whether the body counts as still this frame.
///
/// Two independent tests, and either passing is enough, because they fail on
/// opposite scenes:
///
///   - a body *jittering* in a pile has a real velocity but goes nowhere, and
///     only the displacement test sees through it
///   - a body *creeping* moves too slowly to see but never stops, so its
///     displacement grows until it trips, and only the speed test settles it
///
/// Using either one alone leaves half the piles in the engine awake for ever;
/// see `config.sleep_drift`.
pub fn isStill(self: *const Body) bool {
    if (self.sleepDrift() <= config.sleep_drift) return true;
    return self.vel.len() < config.sleep_linear and self.omega.len() < config.sleep_angular;
}

/// Advance the sleep timer by `dt` seconds and return whether the body is now
/// asleep.
///
/// A body sleeps once `isStill` has held for `config.sleep_time` continuously;
/// moving re-anchors the drift test and starts the wait again. On falling asleep,
/// velocities are zeroed so residual drift cannot accumulate.
///
/// While asleep it also advances `settle_timer`, which is what `World`'s debris
/// phase measures `config.settle_time` against.
///
/// Every kind but `.dynamic` always reports asleep: none of them is simulated,
/// so there is nothing for the sleep check to decide.
pub fn updateSleep(self: *Body, dt: f32) bool {
    if (self.kind != .dynamic) return true;
    if (!self.isStill()) {
        self.restartSleepTest();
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

/// Distance from the centre of mass to the furthest corner of the voxel bounds,
/// in metres, or zero for an empty body.
///
/// The furthest corner of a box from a point is the one picked per axis, so this
/// costs three comparisons rather than eight corner distances. Maintained by
/// `refresh` in `radius`; call that rather than this.
fn boundsRadius(self: *const Body) f32 {
    const b = self.voxelBounds() orelse return 0;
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
    const far = Vec3.init(
        @max(@abs(lo.x - self.com.x), @abs(hi.x - self.com.x)),
        @max(@abs(lo.y - self.com.y), @abs(hi.y - self.com.y)),
        @max(@abs(lo.z - self.com.z), @abs(hi.z - self.com.z)),
    );
    return far.len();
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
/// The order is load-bearing: the narrowphase and destruction both index it to
/// identify a face, so entries must not be reordered. Defined by
/// `geometry/surface.zig`.
pub const neighbours = surface_mod.neighbours;

/// Rebuild `surface` from the voxels.
///
/// Retains the list's capacity, so steady-state rebuilds do not allocate.
///
/// Errors: `error.OutOfMemory`.
///
/// Complexity: O(solid voxels * 6) occupancy queries.
pub fn rebuildSurface(self: *Body, gpa: std.mem.Allocator) !void {
    try surface_mod.rebuild(gpa, &self.grid, &self.surface);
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
    self.radius = self.boundsRadius();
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

test "kinematic and sensor bodies have mass but no inverse mass" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);

    for ([_]Kind{ .kinematic, .sensor }) |kind| {
        var b = Body.init(&pool, kind);
        defer b.deinit(testing.allocator);

        try makeCube(testing.allocator, &b, 3, material.concrete);
        b.recomputeMass();

        try testing.expect(b.mass > 0);
        try testing.expectEqual(@as(f32, 0), b.inv_mass);
        try testing.expect(b.invInertiaWorld().m[0] == 0);

        b.vel = Vec3.init(2, 0, 0);
        b.applyImpulse(Vec3.init(100, 100, 100), Vec3.zero);
        try testing.expect(b.vel.eqlApprox(Vec3.init(2, 0, 0), 0));
        try testing.expect(b.updateSleep(config.dt));
    }
}

test "a kinematic body reports its velocity and a sensor reports none" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);

    var moving = Body.init(&pool, .kinematic);
    defer moving.deinit(testing.allocator);
    try makeCube(testing.allocator, &moving, 2, material.concrete);
    moving.recomputeMass();
    moving.vel = Vec3.init(3, 0, 0);
    try testing.expect(moving.velocityAt(Vec3.zero).eqlApprox(Vec3.init(3, 0, 0), 1e-6));

    var trigger = Body.init(&pool, .sensor);
    defer trigger.deinit(testing.allocator);
    try makeCube(testing.allocator, &trigger, 2, material.concrete);
    trigger.recomputeMass();
    trigger.vel = Vec3.init(3, 0, 0);
    try testing.expect(trigger.velocityAt(Vec3.zero).eqlApprox(Vec3.zero, 0));
}

test "sleep engages only after the body stops moving" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(testing.allocator);

    b.pos = Vec3.init(0, -5, 0);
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

test "either kind of stillness is enough, and moving for real is neither" {
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(testing.allocator);

    // Fast but going nowhere: only the drift test sees through this.
    var shaking = Body.init(&pool, .dynamic);
    defer shaking.deinit(testing.allocator);
    // Too slow to see but never stopping: only the speed test settles this.
    var creeping = Body.init(&pool, .dynamic);
    defer creeping.deinit(testing.allocator);
    // Fast and getting somewhere: neither test passes.
    var leaving = Body.init(&pool, .dynamic);
    defer leaving.deinit(testing.allocator);

    const shake = config.sleep_drift * 0.9;
    const crawl = config.sleep_linear * config.dt * 0.5;
    const flight = config.sleep_linear * config.dt * 10.0;

    var i: usize = 0;
    while (i < 120) : (i += 1) {
        shaking.pos.y = if (i % 2 == 0) shake else -shake;
        shaking.vel = Vec3.init(0, config.sleep_linear * 10.0, 0);

        creeping.pos.y += crawl;
        creeping.vel = Vec3.init(0, config.sleep_linear * 0.5, 0);

        leaving.pos.y += flight;
        leaving.vel = Vec3.init(0, config.sleep_linear * 10.0, 0);

        _ = shaking.updateSleep(config.dt);
        _ = creeping.updateSleep(config.dt);
        _ = leaving.updateSleep(config.dt);
    }

    try testing.expect(shaking.asleep);
    try testing.expect(creeping.asleep);
    try testing.expect(!leaving.asleep);
}

test "recomputing mass does not read as drift" {
    const gpa = testing.allocator;
    var pool: Chunk.Pool = .empty;
    defer pool.deinit(gpa);
    var b = Body.init(&pool, .dynamic);
    defer b.deinit(gpa);
    _ = try b.fillBox(gpa, IVec3.zero, IVec3.init(5, 5, 5), material.concrete);
    try b.refresh(gpa);
    b.anchorSleepTest();

    _ = b.carveSphereLocal(Body.voxelCenter(IVec3.init(0, 0, 0)), config.voxel_size * 2);
    try b.refresh(gpa);

    try testing.expect(b.sleepDrift() < config.sleep_drift);
}
