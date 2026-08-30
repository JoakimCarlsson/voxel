//! A walking character: an axis-aligned box that falls, slides along what it
//! hits, and knows what it is standing on.
//!
//! # The model
//!
//! The controller owns its position and the body follows it. `step` sweeps the
//! box through the world to find a displacement that penetrates nothing, then
//! writes `Body.vel` so the kinematic phase of the next `World.step` lands the
//! body exactly there. The body is `.kinematic`, so it pushes dynamic bodies,
//! can be stood on, and is never moved by the solver.
//!
//! Velocity and never position. `simulation/kinematic.zig` disturbs what a
//! kinematic body walks into only when its `vel` is non-zero, and
//! `Body.velocityAt` reports that same `vel` to every contact resolved against
//! the box. A box moved by assigning `pos` reads to the solver as a static wall
//! that teleports: it neither pushes debris nor carries a rider, and it passes
//! through settled rubble without waking it.
//!
//! Nothing here is simulated. Gravity is integrated by this file, not by the
//! solver, and the box never acts as the first body of a contact pair, so
//! standing in a room costs the narrowphase nothing.
//!
//! # Where it runs
//!
//! `step` issues spatial queries, which are illegal inside a `World.step`
//! phase. Call it from the game's per-fixed-step hook, before `World.step`;
//! see AGENTS.md invariant 18 and `runtime/runtime.zig` for the order.
//!
//! # What it collides with
//!
//! Bodies, and nothing else. The infinite solid plane at y = 0 that the solver
//! uses reaches only bodies that act as the first side of a pair, which is to
//! say awake dynamic ones; it is not a body, so no query sees it and the
//! character would get no contact from it either. `step` clamps the feet to
//! y = 0 instead, so a character that walks off the built terrain stands on the
//! same plane the renderer draws rather than falling for ever.
//!
//! Units: metres, seconds, radians. Right-handed, +Y up.
//!
//! Allocation: `spawn` only. Errors: `error.OutOfMemory` from `spawn`.
//!
//! Nothing damages the box: `World.carveSphere` and `destruction/impact.zig`
//! both refuse a `.kinematic` body, so its voxels and therefore its centre of
//! mass are fixed for its lifetime.
//!
//! Thread safety: none.
const std = @import("std");
const core = @import("core");
const physics = @import("physics");
const voxel = @import("voxel");

const config = core.constants;
const math = core.math;
const material = voxel.material;
const probe_mod = physics.narrowphase.probe;
const query = physics.query;
const Body = physics.Body;
const World = @import("world.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

const Character = @This();

/// World up. The controller is not parameterised by an up direction: the engine
/// is +Y up throughout and a second convention would have to be threaded
/// through every classification here.
const up: Vec3 = .init(0, 1, 0);

/// Probe samples taken along each axis of the box when recovering from a
/// penetration. The lattice is coarser than a voxel, so a spike thinner than
/// its spacing is not felt; the sweep is what keeps the box out of geometry in
/// the first place, and this only recovers from a penetration that already
/// exists.
const recover_samples: [3]u32 = .{ 3, 5, 3 };

/// Recovery passes one `step` runs before moving anyway.
const recover_passes: u32 = 2;

/// Fraction of a measured penetration one recovery pass removes. Under-relaxed
/// so several surfaces pushing different ways converge instead of oscillating.
const recover_rate: f32 = 0.4;

/// Bodies one recovery pass considers. A box overlapping more than this leaves
/// the ones the broadphase reported first, and the next pass sees the rest.
const recover_bodies: usize = 16;

/// Shortest motion worth sweeping for, in metres.
const min_move: f32 = config.voxel_size * 0.01;

/// How the box behaves. Every field has a default; a game overrides what it
/// cares about and leaves the rest.
pub const Params = struct {
    /// Half extents of the collision box, in metres. Rounded up to whole
    /// voxels when the body's grid is filled; `Character.half` is what the box
    /// actually measures.
    ///
    /// 1.6 m tall rather than a person's 1.8: a doorway has to clear the box,
    /// and a two-voxel floor slab under a `door_top` of 19 voxels leaves 1.7 m,
    /// which is what the demo house is built to. A taller character is legal
    /// and will not fit through it.
    half_extents: Vec3 = .init(0.3, 0.8, 0.3),
    /// Eye offset above the feet, in metres.
    eye_height: f32 = 1.5,
    /// Tallest lip the box climbs without jumping, in metres. Three voxels at
    /// `config.voxel_size` 0.1; below one voxel it does nothing.
    step_height: f32 = 0.35,
    /// Steepest surface that still counts as floor, in radians away from up.
    /// Past it a surface is a wall and the box slides along rather than up it.
    floor_max_angle: f32 = 0.8,
    /// How far below the feet `step` reaches to keep contact with a floor it
    /// was already on, in metres. Zero makes the box leave the ground at the
    /// top of every descent and land again a step later.
    snap_length: f32 = 0.35,
    /// Gap kept between the box and whatever it touches, in metres.
    ///
    /// Must stay well under `physics/collision/narrowphase/probe.zig`'s
    /// `speculative_margin` of half a voxel. `sweep` already stops up to half a
    /// voxel early, so a generous skin on top of it puts the box beyond the
    /// distance at which contacts are generated, and it silently stops pushing
    /// anything it walks into.
    skin: f32 = config.voxel_size * 0.05,
    /// Sweeps one `step` may spend redirecting its motion. Each costs one
    /// broadphase descent; four resolves an inside corner.
    max_slides: u32 = 4,
    /// Furthest one `step` pushes the box out of material it is inside, in
    /// metres. A box buried deeper than this leaves over several steps rather
    /// than in one launch.
    max_recovery: f32 = config.voxel_size * 2,
    /// Material the box's voxels are made of. Reached only by code that probes
    /// the character, never by the controller itself.
    fill: u8 = material.steel,
    /// `Body.layer` the box carries, so other queries can single it out.
    layer: u32 = 2,
};

/// What the box is standing on.
pub const Ground = struct {
    /// The body underfoot, or `.none` for the y = 0 plane. A handle, so it
    /// survives a `World.step`.
    body: Body.Id,
    /// Unit world normal of the surface, pointing up out of it.
    normal: Vec3,
    /// Material index underfoot, for footsteps and friction.
    material: u8,
};

/// What the game wants the box to do this step.
pub const Wish = struct {
    /// Desired velocity in world metres per second. The vertical component is
    /// ignored: gravity and `jump` own it.
    move: Vec3 = .zero,
    /// Leave the ground this step. Ignored while airborne, so the caller
    /// latches the press edge rather than the held key.
    jump: bool = false,
    /// Upward speed a jump starts with, in metres per second. 4.5 clears about
    /// a metre under `config.gravity`.
    jump_speed: f32 = 4.5,
};

/// How a surface the box hit was classified.
const Surface = enum { floor, wall, ceiling };

params: Params,
/// The kinematic body the box drives. A handle and never a pointer: collapse
/// destroys and creates bodies inside a step; see AGENTS.md invariant 1.
body: Body.Id,
/// Half extents the body's voxels actually measure, in metres. Whole voxels, so
/// at least `Params.half_extents` and never less.
half: Vec3,
/// Centre of the box's bottom face, in world metres. This is what the
/// controller owns; the body is written from it every step.
pos: Vec3,
/// Velocity in world metres per second, integrated here rather than by the
/// solver. Snapping to a floor moves the box without changing it.
vel: Vec3 = .zero,
/// What the box stands on, or null while airborne.
ground: ?Ground = null,

/// Create a kinematic body for the box and stand it on whatever is below `at`.
///
///   at:     where to look for ground, in world metres, at the feet
///   params: the box's shape and behaviour
///
/// The feet land on the first floor within `Params.step_height` below `at`, and
/// stay at `at` when there is none. Placing by a sweep rather than a literal
/// height is what makes a spawn point survive a scene edit: a body's `pos` is
/// its centre of mass, so the voxel coordinates a scene is built from do not
/// map to world metres by inspection.
///
/// The body is filled solid, so its centre of mass is the centre of the
/// collision box every sweep here is issued from, and `hidden`, so a
/// first-person eye inside it does not see the material it is made of.
///
/// Errors: `error.OutOfMemory`.
pub fn spawn(world: *World, at: Vec3, params: Params) !Character {
    const cells = cellCounts(params.half_extents);
    const id = try world.addBody(.kinematic);
    errdefer world.removeBody(id);

    var self: Character = .{
        .params = params,
        .body = id,
        .half = halfOf(cells),
        .pos = at,
    };

    const body = world.get(id).?;
    body.layer = params.layer;
    body.hidden = true;
    try self.fill(world);

    self.settle(world);
    self.place(world);
    return self;
}

/// Destroy the box's body. The `Character` is unusable afterwards.
pub fn despawn(self: *Character, world: *World) void {
    world.removeBody(self.body);
    self.body = .none;
}

/// Advance the box by one fixed step and write the result to its body.
///
///   wish: what the game wants this step
///   dt:   the fixed step, `config.dt`
///
/// Integrates gravity, resolves the motion against every body in the world,
/// updates `ground`, and sets `Body.vel` so the kinematic phase of the next
/// `World.step` reproduces the displacement exactly. Clamps the feet to y = 0,
/// which no query can see; see this module's header.
///
/// Writes `Body.vel` on every call, including zero when standing still: the
/// kinematic phase damps nothing, so a velocity left behind would carry the box
/// away for ever.
///
/// Gravity is applied only while airborne. A grounded box walks along a purely
/// horizontal motion and stays in contact through `snapToFloor`, which is what
/// keeps a step's sweep axis-aligned: a motion tilted even slightly downwards
/// probes the *side* face of the voxel underfoot rather than its top, so a
/// doormat one voxel thick reads as a wall and stops the box dead. Walking off
/// a ledge is still a fall, because the slide and the snap both fail to find
/// floor and `ground` goes null for the next step.
///
/// Issues up to `Params.max_slides` + 2 sweeps and one overlap query per
/// recovery pass. Illegal inside a `World.step` phase. A no-op once the body no
/// longer resolves. Never allocates.
pub fn step(self: *Character, world: *World, wish: Wish, dt: f32) void {
    if (world.get(self.body) == null) return;

    self.recover(world);

    const was_grounded = self.ground != null;
    var jumped = false;
    self.vel = .init(wish.move.x, if (was_grounded) 0 else self.vel.y + config.gravity * dt, wish.move.z);
    if (wish.jump and was_grounded) {
        self.vel.y = wish.jump_speed;
        jumped = true;
    }

    const start = self.snapshot();
    const motion = self.vel.scale(dt);
    self.ground = null;
    self.slide(world, motion, was_grounded);
    if (was_grounded and !jumped) self.tryStepOver(world, start, motion);
    if (was_grounded and !jumped and self.ground == null and self.vel.y <= 0) {
        self.snapToFloor(world);
    }

    if (self.pos.y <= 0) {
        self.pos.y = 0;
        if (self.ground == null) {
            self.ground = .{ .body = .none, .normal = up, .material = material.air };
        }
    }
    if (self.ground != null and self.vel.y < 0) self.vel.y = 0;

    self.writeBody(world);
}

/// Where the eye sits, in world metres.
pub fn eye(self: *const Character) Vec3 {
    return self.pos.add(up.scale(self.params.eye_height));
}

/// Whether the box is standing on something.
pub fn onGround(self: *const Character) bool {
    return self.ground != null;
}

/// The box's world bounding box, in metres.
pub fn bounds(self: *const Character) Body.Aabb {
    const c = self.centre();
    return .{ .min = c.sub(self.half), .max = c.add(self.half) };
}

// -- the move ----------------------------------------------------------------

/// Advance `pos` along `motion`, stopping at and sliding along what it hits.
///
///   grounded: whether the box was standing on something before the move
///
/// Updates `ground` from any floor met on the way, and removes from `vel` the
/// component each surface took, so the next step does not push into it again.
///
/// A hit whose normal faces the same way as the motion is not an obstruction
/// and is passed through. `sweep` reports distance zero in every direction for
/// a box already touching something, so without this a box that comes to rest
/// flush against a wall can never move away from it again.
fn slide(self: *Character, world: *World, motion: Vec3, grounded: bool) void {
    var remaining = motion;
    var passes: u32 = 0;
    while (passes < self.params.max_slides) : (passes += 1) {
        const distance = remaining.len();
        if (distance <= min_move) return;

        const dir = remaining.scale(1.0 / distance);
        const hit = world.sweep(
            self.shape(),
            self.centre(),
            dir,
            distance + self.params.skin,
            self.filter(),
        ) orelse {
            self.pos = self.pos.add(remaining);
            return;
        };

        if (hit.normal.dot(dir) >= 0) {
            self.pos = self.pos.add(remaining);
            return;
        }

        const advance = std.math.clamp(hit.distance - self.params.skin, 0, distance);
        self.pos = self.pos.add(dir.scale(advance));

        const surface = self.classify(hit.normal);
        if (surface == .floor) {
            self.ground = .{
                .body = hit.body,
                .normal = hit.normal,
                .material = hit.material,
            };
        }

        const left = dir.scale(distance - advance);
        remaining = self.deflect(left, hit.normal, surface, grounded);
        self.vel = self.deflect(self.vel, hit.normal, surface, grounded);
    }
}

/// The controller state one attempt at a move starts from, so a second attempt
/// can be tried against the first and the better of the two kept.
const Trial = struct { pos: Vec3, vel: Vec3, ground: ?Ground };

fn snapshot(self: *const Character) Trial {
    return .{ .pos = self.pos, .vel = self.vel, .ground = self.ground };
}

fn restore(self: *Character, trial: Trial) void {
    self.pos = trial.pos;
    self.vel = trial.vel;
    self.ground = trial.ground;
}

/// Retry a move that a wall cut short, lifted over the lip that stopped it.
///
/// Runs the up / forward / down probe from `start` and keeps its result only
/// when it lands on a floor and reaches further along the ground than the plain
/// slide did. Trying both and keeping the better one is what stops the box
/// climbing a wall it merely brushed at the base.
///
/// Costs nothing on a step that was not blocked, which is almost all of them.
/// Never called while airborne: lifting the box in mid-air is levitation.
fn tryStepOver(self: *Character, world: *World, start: Trial, motion: Vec3) void {
    const flat = flatten(motion);
    const wanted = flat.len();
    if (wanted <= min_move) return;

    const plain = self.snapshot();
    if (travelled(start.pos, plain.pos) >= wanted - min_move) return;

    self.restore(start);
    self.ground = null;
    const ok = self.stepOver(world, flat);
    if (ok and travelled(start.pos, self.pos) > travelled(start.pos, plain.pos)) {
        return;
    }
    self.restore(plain);
}

/// Lift the box, carry it along `motion`, and set it down again.
///
/// Returns whether it landed on a floor. A false return leaves `pos` wherever
/// the attempt reached, so the caller restores its own snapshot.
fn stepOver(self: *Character, world: *World, motion: Vec3) bool {
    const lift = self.clearance(world, up, self.params.step_height);
    if (lift <= min_move) return false;

    self.pos.y += lift;
    self.slide(world, motion, true);
    return self.dropToFloor(world, lift + self.params.snap_length);
}

/// How far the box may move along `dir` before it touches something, in metres,
/// never more than `limit`.
fn clearance(self: *const Character, world: *World, dir: Vec3, limit: f32) f32 {
    const hit = world.sweep(
        self.shape(),
        self.centre(),
        dir,
        limit + self.params.skin,
        self.filter(),
    ) orelse return limit;
    if (hit.normal.dot(dir) >= 0) return limit;
    return std.math.clamp(hit.distance - self.params.skin, 0, limit);
}

/// Horizontal distance between two positions, in metres.
fn travelled(from: Vec3, to: Vec3) f32 {
    return flatten(to.sub(from)).len();
}

/// `v` with its vertical component removed.
fn flatten(v: Vec3) Vec3 {
    return .init(v.x, 0, v.z);
}

/// `v` redirected by a surface it ran into.
///
/// A wall met while standing keeps only its horizontal tangent, so walking into
/// a steep face slides along it rather than up it. Every other case is the plain
/// projection onto the surface plane.
fn deflect(self: *const Character, v: Vec3, normal: Vec3, surface: Surface, grounded: bool) Vec3 {
    _ = self;
    if (surface != .wall or !grounded) return slideAlong(v, normal);
    const tangent = up.cross(normal).normalize();
    if (tangent.eqlApprox(.zero, 1e-6)) return slideAlong(v, normal);
    return tangent.scale(v.dot(tangent));
}

/// Which kind of surface a normal describes, by its angle from up.
fn classify(self: *const Character, normal: Vec3) Surface {
    const limit = @cos(self.params.floor_max_angle);
    const facing = normal.dot(up);
    if (facing >= limit) return .floor;
    if (facing <= -limit) return .ceiling;
    return .wall;
}

/// Reach down for a floor the box has just left, and stand on it when it is
/// within `Params.snap_length`.
///
/// Only the vertical part of the result is taken: a sweep grazing a slope
/// reports a diagonal travel, and following it sideways would drift the box
/// along every surface it walks down.
fn snapToFloor(self: *Character, world: *World) void {
    _ = self.dropToFloor(world, @max(self.params.snap_length, self.params.skin));
}

/// Lower the box onto the first floor within `reach` below it, and report
/// whether it found one.
///
/// Only the vertical part of the sweep's travel is taken: a sweep grazing a
/// slope reports a diagonal, and following it sideways would drift the box
/// along every surface it walks down. A hit that is not floor leaves the box
/// where it was.
fn dropToFloor(self: *Character, world: *World, reach: f32) bool {
    const hit = world.sweep(
        self.shape(),
        self.centre(),
        up.neg(),
        reach + self.params.skin,
        self.filter(),
    ) orelse return false;
    if (self.classify(hit.normal) != .floor) return false;

    self.pos.y -= std.math.clamp(hit.distance - self.params.skin, 0, reach);
    self.ground = .{ .body = hit.body, .normal = hit.normal, .material = hit.material };
    return true;
}

/// Stand the box on the first floor within `Params.step_height` below `pos`,
/// and free it from anything it spawned inside. Used by `spawn` only.
fn settle(self: *Character, world: *World) void {
    self.recover(world);
    _ = self.dropToFloor(world, self.params.step_height);
}

// -- recovery ----------------------------------------------------------------

/// Push the box out of any material it is already inside.
///
/// `physics/world/sweep.zig` resolves no penetration, so this is the only thing
/// that frees a box spawned inside a wall or one a collapse has closed around.
/// It probes a fixed lattice of points over the box against every overlapping
/// body and moves along the deepest normal, under-relaxed, for at most
/// `recover_passes` passes and `Params.max_recovery` metres in total.
///
/// `probe` reaches one voxel past a surface, so a box buried deeper has no face
/// to push against and is lifted along up instead. That case is a box entombed
/// rather than clipped, and lifting is the only answer that always terminates.
fn recover(self: *Character, world: *World) void {
    var budget = self.params.max_recovery;
    var pass: u32 = 0;
    while (pass < recover_passes and budget > 0) : (pass += 1) {
        var slots: [recover_bodies]query.Overlap = undefined;
        const found = world.overlapAabb(self.bounds(), self.filter(), &slots);
        if (found.items.len == 0) return;

        const push = self.deepestPush(world, found.items);
        if (push.eqlApprox(.zero, 1e-9)) {
            self.pos = self.pos.add(up.scale(@min(budget, config.voxel_size)));
            return;
        }

        const distance = @min(push.len(), budget);
        self.pos = self.pos.add(push.normalize().scale(distance));
        budget -= distance;
    }
}

/// The move that would clear the deepest penetration found over `overlaps`,
/// scaled by `recover_rate`. Zero when no sampled point is inside material.
fn deepestPush(self: *const Character, world: *World, overlaps: []const query.Overlap) Vec3 {
    var deepest: f32 = 0;
    var normal: Vec3 = .zero;
    for (overlaps) |o| {
        const other = world.get(o.body) orelse continue;
        var it = self.sampleIterator();
        while (it.next()) |point| {
            const hit = probe_mod.probe(other, point) orelse continue;
            if (hit.distance >= 0 or -hit.distance <= deepest) continue;
            deepest = -hit.distance;
            normal = hit.normal;
        }
    }
    if (deepest == 0) return .zero;
    return normal.scale((deepest + self.params.skin) * recover_rate);
}

/// Points on and inside the box that `recover` probes, in a fixed order so two
/// runs push the same way.
const SampleIterator = struct {
    min: Vec3,
    span: Vec3,
    i: u32 = 0,

    const count = recover_samples[0] * recover_samples[1] * recover_samples[2];

    fn next(it: *SampleIterator) ?Vec3 {
        if (it.i == count) return null;
        const i = it.i;
        it.i += 1;
        return it.min.add(.init(
            it.span.x * fraction(i % recover_samples[0], recover_samples[0]),
            it.span.y * fraction((i / recover_samples[0]) % recover_samples[1], recover_samples[1]),
            it.span.z * fraction(i / (recover_samples[0] * recover_samples[1]), recover_samples[2]),
        ));
    }

    fn fraction(i: u32, n: u32) f32 {
        return @as(f32, @floatFromInt(i)) / @as(f32, @floatFromInt(n - 1));
    }
};

fn sampleIterator(self: *const Character) SampleIterator {
    const box = self.bounds();
    return .{ .min = box.min, .span = box.max.sub(box.min) };
}

// -- the body ----------------------------------------------------------------

/// Fill the body's grid with a solid box and refresh its derived data.
///
/// Solid rather than hollow so the centre of mass is the centre of the box,
/// which is the origin every sweep in this file is issued from. Marks the
/// broadphase stale, because a voxel edit applied straight to a `*Body` is one
/// the world never saw; see AGENTS.md invariant 21.
///
/// Errors: `error.OutOfMemory`.
fn fill(self: *Character, world: *World) !void {
    const body = world.get(self.body) orelse return;
    const cells = cellCounts(self.params.half_extents);
    _ = try body.fillBox(
        world.gpa,
        .zero,
        .init(cells.x - 1, cells.y - 1, cells.z - 1),
        self.params.fill,
    );
    try body.refresh(world.gpa);
    world.invalidateIndex();
}

/// Put the body on `pos` outright, and leave it still.
///
/// The one place the body's pose is assigned rather than driven, because at
/// spawn there is no previous pose to travel from: a velocity large enough to
/// cross the world in one step would disturb everything along the way and
/// launch whatever it touched. Marks the broadphase stale, because a pose write
/// leaves the tree describing the box the body used to occupy.
fn place(self: *const Character, world: *World) void {
    const body = world.get(self.body) orelse return;
    body.pos = self.centre();
    body.vel = .zero;
    body.omega = .zero;
    world.invalidateIndex();
}

/// Set the body's velocity so the kinematic phase lands it on `pos`.
///
/// See this module's header for why this is a velocity and not a position.
fn writeBody(self: *const Character, world: *World) void {
    const body = world.get(self.body) orelse return;
    body.vel = self.centre().sub(body.pos).scale(1.0 / config.dt);
    body.omega = .zero;
}

// -- geometry ----------------------------------------------------------------

/// Centre of the box, in world metres. `pos` is the centre of its bottom face.
fn centre(self: *const Character) Vec3 {
    return self.pos.add(up.scale(self.half.y));
}

fn shape(self: *const Character) query.Shape {
    return .{ .aabb = self.half };
}

fn filter(self: *const Character) query.Filter {
    return .{ .ignore = self.body };
}

/// Voxels along each axis of a box with the given half extents, rounded up so
/// the box is never smaller than asked for and never zero.
fn cellCounts(half_extents: Vec3) IVec3 {
    return .init(
        cellsAlong(half_extents.x),
        cellsAlong(half_extents.y),
        cellsAlong(half_extents.z),
    );
}

fn cellsAlong(half_extent: f32) i32 {
    const n: i32 = @intFromFloat(@ceil(2 * half_extent / config.voxel_size));
    return @max(1, n);
}

/// Half extents in metres of a box that many voxels across.
fn halfOf(cells: IVec3) Vec3 {
    return cells.toVec3().scale(config.voxel_size * 0.5);
}

/// `v` with the component along `normal` removed.
fn slideAlong(v: Vec3, normal: Vec3) Vec3 {
    return v.sub(normal.scale(v.dot(normal)));
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// A world with static slabs, and the helpers a character test needs.
const Fixture = struct {
    world: World,

    fn init() !Fixture {
        return .{ .world = try World.init(testing.allocator) };
    }

    fn deinit(self: *Fixture) void {
        self.world.deinit();
    }

    /// Add a static body filling the inclusive voxel box `lo`..`hi`.
    fn slab(self: *Fixture, lo: IVec3, hi: IVec3, mat: u8) !Body.Id {
        const id = try self.world.addBody(.static);
        const body = self.world.get(id).?;
        _ = try body.fillBox(self.world.gpa, lo, hi, mat);
        try body.refresh(self.world.gpa);
        self.world.invalidateIndex();
        return id;
    }

    fn box(self: *Fixture, id: Body.Id) Body.Aabb {
        return self.world.get(id).?.worldAabb().?;
    }

    /// Run `steps` fixed steps in the order `runtime.run` drives them.
    fn run(self: *Fixture, c: *Character, wish: Wish, steps: u32) !void {
        for (0..steps) |_| {
            c.step(&self.world, wish, config.dt);
            _ = try self.world.step();
        }
    }
};

test "a character falls until it lands on a floor and then stops" {
    var f = try Fixture.init();
    defer f.deinit();
    const floor = try f.slab(.init(-30, 0, -30), .init(30, 4, 30), material.concrete);
    const top = f.box(floor).max.y;

    var c = try Character.spawn(&f.world, .init(0, top + 3, 0), .{});
    defer c.despawn(&f.world);
    try testing.expect(!c.onGround());

    try f.run(&c, .{}, 180);

    try testing.expect(c.onGround());
    try testing.expectApproxEqAbs(top, c.pos.y, config.voxel_size);
    try testing.expectApproxEqAbs(@as(f32, 0), c.vel.y, 1e-3);
}

test "a character standing still leaves no velocity on its body" {
    var f = try Fixture.init();
    defer f.deinit();
    const floor = try f.slab(.init(-30, 0, -30), .init(30, 4, 30), material.concrete);

    var c = try Character.spawn(&f.world, .init(0, f.box(floor).max.y, 0), .{});
    defer c.despawn(&f.world);

    try f.run(&c, .{}, 120);

    try testing.expect(f.world.get(c.body).?.vel.eqlApprox(.zero, 1e-4));
}

test "the body ends a step exactly where the controller put the box" {
    var f = try Fixture.init();
    defer f.deinit();
    const floor = try f.slab(.init(-30, 0, -30), .init(30, 4, 30), material.concrete);

    var c = try Character.spawn(&f.world, .init(0, f.box(floor).max.y, 0), .{});
    defer c.despawn(&f.world);

    try f.run(&c, .{ .move = .init(2, 0, 0) }, 30);

    const body = f.world.get(c.body).?;
    try testing.expect(body.pos.eqlApprox(c.centre(), 1e-4));
}

test "a character walking into a wall slides along it and does not climb it" {
    var f = try Fixture.init();
    defer f.deinit();

    const id = try f.world.addBody(.static);
    const body = f.world.get(id).?;
    _ = try body.fillBox(f.world.gpa, .init(0, 0, 0), .init(120, 4, 120), material.concrete);
    _ = try body.fillBox(f.world.gpa, .init(60, 5, 0), .init(62, 40, 120), material.brick);
    try body.refresh(f.world.gpa);
    f.world.invalidateIndex();

    const origin = f.box(id).min;
    const floor_top = origin.y + 5 * config.voxel_size;
    const wall_x = origin.x + 60 * config.voxel_size;
    const start = Vec3.init(origin.x + 3.0, floor_top, origin.z + 3.0);

    var c = try Character.spawn(&f.world, start, .{});
    defer c.despawn(&f.world);

    try f.run(&c, .{ .move = .init(3, 0, 3) }, 90);

    try testing.expect(c.onGround());
    try testing.expect(c.pos.x < wall_x);
    try testing.expect(c.pos.z > start.z + 2.0);
    try testing.expectApproxEqAbs(floor_top, c.pos.y, config.voxel_size);
}

test "a character spawned inside solid material pushes itself out of it" {
    var f = try Fixture.init();
    defer f.deinit();
    const block = try f.slab(.init(-20, 0, -20), .init(20, 30, 20), material.concrete);
    const box = f.box(block);

    var c = try Character.spawn(&f.world, .init(0, (box.min.y + box.max.y) * 0.5, 0), .{});
    defer c.despawn(&f.world);

    try f.run(&c, .{}, 240);

    try testing.expect(c.pos.y >= box.max.y - config.voxel_size);
    try testing.expect(c.onGround());
}

test "a character walking off the built terrain does not fall through the world" {
    var f = try Fixture.init();
    defer f.deinit();
    _ = try f.slab(.init(0, 0, 0), .init(4, 4, 4), material.concrete);

    var c = try Character.spawn(&f.world, .init(20, 5, 20), .{});
    defer c.despawn(&f.world);

    try f.run(&c, .{}, 240);

    try testing.expectApproxEqAbs(@as(f32, 0), c.pos.y, 1e-4);
    try testing.expect(c.onGround());
}

test "the box's centre of mass is the centre of the box every sweep assumes" {
    var f = try Fixture.init();
    defer f.deinit();

    var c = try Character.spawn(&f.world, .init(0, 10, 0), .{});
    defer c.despawn(&f.world);

    try testing.expect(f.world.get(c.body).?.pos.eqlApprox(c.centre(), 1e-5));
}

test "the box is whole voxels and never smaller than asked for" {
    const half = Vec3.init(0.25, 0.85, 0.25);
    const cells = cellCounts(half);
    const got = halfOf(cells);

    try testing.expect(got.x >= half.x);
    try testing.expect(got.y >= half.y);
    try testing.expect(got.z >= half.z);
    try testing.expectEqual(@as(i32, 5), cells.x);
    try testing.expectEqual(@as(i32, 17), cells.y);
}

test "a degenerate box still has one voxel along every axis" {
    try testing.expect(cellCounts(Vec3.zero).eql(IVec3.init(1, 1, 1)));
}

test "a character steps up a lip shorter than its step height" {
    var f = try Fixture.init();
    defer f.deinit();

    const id = try f.world.addBody(.static);
    const body = f.world.get(id).?;
    _ = try body.fillBox(f.world.gpa, .init(0, 0, 0), .init(120, 4, 60), material.concrete);
    _ = try body.fillBox(f.world.gpa, .init(0, 0, 61), .init(120, 6, 120), material.concrete);
    try body.refresh(f.world.gpa);
    f.world.invalidateIndex();

    const origin = f.box(id).min;
    const lower = origin.y + 5 * config.voxel_size;
    const upper = origin.y + 7 * config.voxel_size;
    const start = Vec3.init(origin.x + 6.0, lower, origin.z + 3.0);

    var c = try Character.spawn(&f.world, start, .{});
    defer c.despawn(&f.world);

    try f.run(&c, .{ .move = .init(0, 0, 2) }, 120);

    try testing.expect(c.onGround());
    try testing.expect(c.pos.z > origin.z + 6.2);
    try testing.expectApproxEqAbs(upper, c.pos.y, config.voxel_size);
}

test "a character does not climb a wall taller than its step height" {
    var f = try Fixture.init();
    defer f.deinit();

    const id = try f.world.addBody(.static);
    const body = f.world.get(id).?;
    _ = try body.fillBox(f.world.gpa, .init(0, 0, 0), .init(120, 4, 60), material.concrete);
    _ = try body.fillBox(f.world.gpa, .init(0, 0, 61), .init(120, 20, 120), material.concrete);
    try body.refresh(f.world.gpa);
    f.world.invalidateIndex();

    const origin = f.box(id).min;
    const lower = origin.y + 5 * config.voxel_size;
    const start = Vec3.init(origin.x + 6.0, lower, origin.z + 3.0);

    var c = try Character.spawn(&f.world, start, .{});
    defer c.despawn(&f.world);

    try f.run(&c, .{ .move = .init(0, 0, 2) }, 120);

    try testing.expect(c.onGround());
    try testing.expectApproxEqAbs(lower, c.pos.y, config.voxel_size);
    try testing.expect(c.pos.z < origin.z + 6.2);
}

test "a character walking down a stair never leaves the ground" {
    var f = try Fixture.init();
    defer f.deinit();

    const id = try f.world.addBody(.static);
    const body = f.world.get(id).?;
    var stair: i32 = 0;
    while (stair < 8) : (stair += 1) {
        _ = try body.fillBox(
            f.world.gpa,
            .init(0, 0, stair * 10),
            .init(60, 20 - stair * 2, stair * 10 + 9),
            material.concrete,
        );
    }
    try body.refresh(f.world.gpa);
    f.world.invalidateIndex();

    const origin = f.box(id).min;
    const start = Vec3.init(origin.x + 3.0, origin.y + 21 * config.voxel_size, origin.z + 0.4);

    var c = try Character.spawn(&f.world, start, .{});
    defer c.despawn(&f.world);
    try f.run(&c, .{}, 30);
    try testing.expect(c.onGround());

    for (0..150) |_| {
        c.step(&f.world, .{ .move = .init(0, 0, 1.5) }, config.dt);
        _ = try f.world.step();
        try testing.expect(c.onGround());
    }
    try testing.expect(c.pos.z > origin.z + 3.0);
    try testing.expect(c.pos.y < start.y - 0.5);
}
