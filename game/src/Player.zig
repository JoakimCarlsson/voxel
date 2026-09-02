//! The player: what the keys and the mouse mean.
//!
//! One entity in the game's `entities.Store`, owning the kinematic body of a
//! `v.Character`. The camera is not the player any more: it is written from the
//! character's eye once per fixed step, so the view is wherever the body ended
//! up rather than wherever the keys pointed.
//!
//! `input` runs once per frame and reads the keyboard; `update` runs once per
//! fixed step and is where the character actually moves, because the controller
//! is stable only at `config.dt`. See `runtime/runtime.zig` for the order.
//!
//! Units: metres and radians per second. Looking is scaled by the frame's real
//! `dt`; walking is not, because it is a velocity handed to a fixed step.
//!
//! Controls: `WASD` walk, `shift` run, `space` jump, mouse or arrows to look,
//! left mouse to throw a stone, right mouse to fire the cutting beam.
//!
//! Looking is free: the runtime holds the pointer while the game has it, and
//! releases it whenever F1 gives the mouse to the debug UI, the simulation is
//! paused or the window loses focus. `Frame.pointer_locked` says which, and the
//! mouse is read only when it is set.
//!
//! Any query added here must ignore the player's own body: the eye sits inside
//! the character's voxels, so an unfiltered ray hits the player at zero range.
//!
//! Allocation: `spawn` only. Thread safety: none.
const v = @import("engine");
const runtime = @import("runtime");

const Vec3 = v.math.Vec3;

const Player = @This();

/// Walking speed, in metres per second.
pub const walk_speed: f32 = 3.0;

/// Speed while the run key is held, in metres per second.
pub const run_speed: f32 = 6.0;

/// Upward speed a jump starts with, in metres per second. Clears about 1 m
/// under `config.gravity`, which is three times the character's step height.
pub const jump_speed: f32 = 4.5;

/// Radians of turn per pixel of mouse movement.
pub const mouse_sensitivity: f32 = 0.0025;

/// Edge length of a thrown stone, in voxels. Four voxels is 40 cm and about
/// 173 kg of `material.stone`, which is what gives the throw its bite: the
/// impact phase breaks whatever the contact's force exceeds, and force is the
/// stone's momentum arriving over one step.
pub const stone_voxels: i32 = 4;

/// Speed a stone leaves the hand at, in metres per second.
pub const stone_speed: f32 = 22.0;

/// How far ahead of the eye a stone starts, in metres. Far enough to clear the
/// player's own collision box when looking level, with room for the stone's own
/// half-extent.
pub const stone_offset: f32 = 1.2;

/// Seconds between throws while the trigger is held.
pub const throw_interval: f32 = 0.35;

/// Dynamic bodies past which no more stones are thrown, leaving room for the
/// debris a throw creates. A refused throw is not an error; see AGENTS.md
/// invariant 4.
pub const stone_budget: u32 = 192;

/// How far the beam reaches, in metres.
pub const beam_range: f32 = 60.0;

/// Radius of the sphere each bite of the beam carves, in metres. Under two
/// voxels, so the beam bores a hole rather than opening a room.
pub const beam_radius: f32 = 0.18;

/// Seconds between bites while the beam is held, so it eats at the same rate
/// whatever the frame rate is.
pub const beam_interval: f32 = 0.03;

/// Where the beam's line is drawn from, relative to the eye: down and to the
/// right, so the segment is visible instead of collapsing onto the crosshair.
const beam_muzzle: struct { right: f32, up: f32, forward: f32 } =
    .{ .right = 0.22, .up = -0.18, .forward = 0.3 };

/// Colour of the beam's line, and of the cross at what it is eating.
const beam_color: v.canvas.Color = 0x40ffd0;

/// One frame of the beam, for `drawBeam`.
const Beam = struct {
    /// Where the line starts, in world metres.
    from: Vec3,
    /// Where it ends: the surface it hit, or the end of its range.
    to: Vec3,
    /// Whether `to` is a surface rather than thin air.
    connected: bool,
};

/// The body the player walks with, or null before `spawn`. An entity created
/// without one still updates; it simply does not move.
character: ?v.Character = null,

/// What `input` asked the character to do, applied by the next `update`.
wish: v.Character.Wish = .{},

/// True while the jump key is held, so one press jumps once.
jump_edge: bool = false,

/// Seconds left before the next stone may be thrown.
cooldown: f32 = 0,

/// Seconds left before the beam takes its next bite.
beam_cooldown: f32 = 0,

/// This frame's beam, or null while the trigger is up. Written by `input` and
/// read by `drawBeam`; it is presentation, so nothing simulated reads it.
beam: ?Beam = null,

/// Create the player's character and stand it on the ground under `feet`.
///
///   feet: world position to spawn at, in metres
///
/// Returns the character's body so the caller can link it to the entity.
///
/// Errors: `error.OutOfMemory`.
pub fn spawn(self: *Player, world: *v.World, feet: Vec3) !v.Body.Id {
    self.character = try v.Character.spawn(world, feet, .{});
    return self.character.?.body;
}

/// Apply one frame of input: point the camera at the eye, look, record where to
/// walk, throw a stone if the left trigger is down, and cut with the beam if
/// the right one is.
///
/// Walking is a wish the fixed step consumes, so a fast frame rate does not walk
/// further than a slow one. A throw happens here rather than in `update`
/// because it is one-shot: the stone is a body from that moment on and the
/// solver owns it.
///
/// Errors: `error.OutOfMemory` from creating a stone.
pub fn input(self: *Player, world: *v.World, cam: *v.view.Camera, frame: runtime.Frame) !void {
    if (self.eye()) |at| cam.pos = at;
    look(cam, frame);
    self.wishFrom(cam, frame);
    try self.throwStone(world, cam, frame);
    self.fireBeam(world, cam, frame);
}

/// Walk the character by one fixed step.
///
///   world: swept by the character; no step is running
///   dt:    the fixed step, `config.dt`
///
/// A player that has not been given a character does nothing. Never allocates.
pub fn update(self: *Player, world: *v.World, dt: f32) void {
    const c = &(self.character orelse return);
    c.step(world, self.wish, dt);
    self.wish.jump = false;
}

/// Where the player's eye is, or null before `spawn`.
pub fn eye(self: *const Player) ?Vec3 {
    const c = self.character orelse return null;
    return c.eye();
}

/// Record where this frame's keys want the character to walk, and latch a jump
/// on the press edge of the jump key.
///
/// The direction is the camera's, flattened: looking up or down does not slow
/// walking or lift the player off the ground.
fn wishFrom(self: *Player, cam: *const v.view.Camera, frame: runtime.Frame) void {
    const in = frame.input;
    const b = cam.basis();
    const forward = Vec3.init(b.forward.x, 0, b.forward.z).normalize();

    var dir: Vec3 = .zero;
    if (in.isDown(.w)) dir = dir.add(forward);
    if (in.isDown(.s)) dir = dir.sub(forward);
    if (in.isDown(.d)) dir = dir.add(b.right);
    if (in.isDown(.a)) dir = dir.sub(b.right);

    const speed: f32 = if (in.isDown(.shift)) run_speed else walk_speed;
    self.wish.move = dir.normalize().scale(speed);
    self.wish.jump_speed = jump_speed;

    if (!in.isDown(.space)) {
        self.jump_edge = false;
    } else if (!self.jump_edge) {
        self.jump_edge = true;
        self.wish.jump = true;
    }
}

/// Apply this frame's look input to `cam`: the arrow keys at 1.8 rad/s, plus
/// the mouse whenever the runtime is holding the pointer.
///
/// The mouse is only read while `Frame.pointer_locked`. With the pointer
/// released the same movement is the user reaching for an overlay widget, and
/// turning the camera on it swings the view every time they click one.
fn look(cam: *v.view.Camera, frame: runtime.Frame) void {
    const in = frame.input;
    const look_speed: f32 = 1.8 * frame.dt;
    var dyaw: f32 = 0;
    var dpitch: f32 = 0;
    if (in.isDown(.left)) dyaw -= look_speed;
    if (in.isDown(.right)) dyaw += look_speed;
    if (in.isDown(.up)) dpitch += look_speed;
    if (in.isDown(.down)) dpitch -= look_speed;

    if (frame.pointer_locked) {
        dyaw += in.delta.dx * mouse_sensitivity;
        dpitch -= in.delta.dy * mouse_sensitivity;
    }
    if (dyaw != 0 or dpitch != 0) cam.look(dyaw, dpitch);
}

/// Spend the cooldown and throw a stone along the camera's forward axis.
///
/// The stone is an ordinary dynamic body of `material.stone`, so nothing here
/// decides what it breaks: it flies under gravity, the solver resolves the
/// contact it makes, and `destruction/impact.zig` fails whatever material that
/// contact's force exceeded. A stone that hits concrete at speed craters it; the
/// same stone lobbed gently bounces off, because the force is the momentum
/// arriving over one step.
///
/// Refuses to throw past `stone_budget` dynamic bodies, so a scene cannot be
/// filled with stones until the debris phase has room to work.
///
/// Errors: `error.OutOfMemory`.
fn throwStone(self: *Player, world: *v.World, cam: *const v.view.Camera, frame: runtime.Frame) !void {
    if (self.cooldown > 0) self.cooldown = @max(0, self.cooldown - frame.dt);
    if (self.cooldown != 0) return;
    if (!firing(frame)) return;
    if (world.dynamicCount() >= stone_budget) return;

    const dir = cam.basis().forward;
    _ = try spawnStone(world, cam.pos.add(dir.scale(stone_offset)), dir.scale(stone_speed));
    self.cooldown = throw_interval;
}

/// Create one stone at `at` travelling at `vel`, and return its body.
///
/// The grid is filled first and the pose written after, because `Body.refresh`
/// moves `pos` onto the centre of mass; `anchorSleepTest` then re-anchors the
/// sleep drift test so the placement does not read as drift (AGENTS.md
/// invariant 28).
///
/// Errors: `error.OutOfMemory`.
fn spawnStone(world: *v.World, at: Vec3, vel: Vec3) !v.Body.Id {
    const id = try world.addBody(.dynamic);
    errdefer world.removeBody(id);

    const body = world.get(id).?;
    const hi = stone_voxels - 1;
    _ = try body.fillBox(world.gpa, .zero, .init(hi, hi, hi), v.material.stone);
    try body.refresh(world.gpa);

    body.pos = at;
    body.vel = vel;
    body.anchorSleepTest();
    body.wake();
    world.invalidateIndex();
    return id;
}

/// Fire the cutting beam: cast along the camera's forward axis and carve a
/// sphere out of whatever it lands on.
///
/// The carve is `World.carveSphere`, so the beam is not a special case in the
/// engine: the hole wakes the body, the next step relabels it, and anything the
/// hole stopped holding up falls. Kinematic bodies -- the player's own box
/// included -- are left alone by the carve, and the cast ignores the player's
/// body as well, because the eye sits inside it.
///
/// Bites are spent on `beam_interval` rather than once per frame, so the rate
/// the beam eats at does not follow the frame rate. The line is recorded every
/// frame regardless, so it is drawn continuously while held.
///
/// Never allocates: carving only removes voxels.
fn fireBeam(self: *Player, world: *v.World, cam: *const v.view.Camera, frame: runtime.Frame) void {
    if (self.beam_cooldown > 0) self.beam_cooldown = @max(0, self.beam_cooldown - frame.dt);
    if (!beaming(frame)) {
        self.beam = null;
        return;
    }

    const b = cam.basis();
    const from = cam.pos
        .add(b.right.scale(beam_muzzle.right))
        .add(b.up.scale(beam_muzzle.up))
        .add(b.forward.scale(beam_muzzle.forward));

    const hit = world.raycast(
        .{ .origin = cam.pos, .dir = b.forward, .max_distance = beam_range },
        .{ .ignore = self.bodyId() },
    );
    const to = if (hit) |h| h.point else cam.pos.add(b.forward.scale(beam_range));
    self.beam = .{ .from = from, .to = to, .connected = hit != null };

    if (hit == null or self.beam_cooldown != 0) return;
    self.beam_cooldown = beam_interval;
    _ = world.carveSphere(to.add(b.forward.scale(beam_radius * 0.5)), beam_radius);
}

/// The player's own body, or `.none` before `spawn`. What a query must ignore.
fn bodyId(self: *const Player) v.Body.Id {
    const c = self.character orelse return .none;
    return c.body;
}

/// Whether the beam trigger is held.
fn beaming(frame: runtime.Frame) bool {
    return frame.pointer_locked and frame.input.isDown(.rmb);
}

/// Draw this frame's beam, if it is firing, as a line from the muzzle to what
/// it is cutting, with a cross marking the bite.
///
///   cam: the camera `target` was composited for; the projection is its own
///
/// Draws nothing while the trigger is up. Not depth tested, like every
/// wireframe: the beam is drawn over the wall it ends in.
pub fn drawBeam(self: *const Player, target: *v.canvas.Canvas, cam: v.view.Camera) void {
    const b = self.beam orelse return;
    v.wireframe.line(target, cam, b.from, b.to, beam_color);
    if (b.connected) v.wireframe.cross(target, cam, b.to, beam_radius * 1.5, beam_color);
}

/// Whether the throw trigger is held.
///
/// The mouse counts only while the runtime holds the pointer, so a click aimed
/// at an overlay widget does not also throw a stone through it.
fn firing(frame: runtime.Frame) bool {
    return frame.pointer_locked and frame.input.isDown(.lmb);
}

/// A small crosshair marking the centre of the view. Drawn at native
/// resolution, so it stays one pixel thick whatever the render scale is.
pub fn drawCrosshair(target: *v.canvas.Canvas) void {
    const cx = @divTrunc(target.width, 2);
    const cy = @divTrunc(target.height, 2);
    const arm = 6;
    target.fill(.init(cx - arm, cy, arm * 2 + 1, 1), 0xffffff);
    target.fill(.init(cx, cy - arm, 1, arm * 2 + 1), 0xffffff);
    target.fill(.init(cx - 1, cy - 1, 3, 3), 0x000000);
    target.fill(.init(cx, cy, 1, 1), 0xffffff);
}

// -- tests -------------------------------------------------------------------

const std = @import("std");
const testing = std.testing;

test "the player spawns standing on the ground and stays there" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    _ = try @import("scenes.zig").room(&world);
    _ = try world.step();

    var player: Player = .{};
    _ = try player.spawn(&world, @import("options.zig").player_spawn);
    try testing.expect(player.character.?.onGround());

    const settled = player.character.?.pos;

    for (0..60) |_| {
        player.update(&world, v.config.dt);
        _ = try world.step();
    }

    try testing.expect(player.character.?.onGround());
    try testing.expect(player.character.?.pos.eqlApprox(settled, v.config.voxel_size));
}

test "a player with no character still updates and simply does not move" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    var player: Player = .{};
    player.update(&world, v.config.dt);
    try testing.expect(player.eye() == null);
    try testing.expect(player.character == null);
}

test "the player can walk in through the demo house's front door" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    _ = try @import("scenes.zig").room(&world);
    _ = try world.step();

    var player: Player = .{};
    _ = try player.spawn(&world, @import("options.zig").player_spawn);
    const start_z = player.character.?.pos.z;

    var cam = @import("options.zig").interactive_camera;
    const forward = Vec3.init(cam.basis().forward.x, 0, cam.basis().forward.z).normalize();
    player.wish = .{ .move = forward.scale(walk_speed) };

    for (0..150) |_| {
        player.update(&world, v.config.dt);
        _ = try world.step();
    }

    const c = player.character.?;
    try testing.expect(c.onGround());
    try testing.expect(c.pos.z > start_z + 1.0);
}

/// A frame carrying one mouse movement, with the pointer held or released.
fn lookFrame(dx: f32, locked: bool) runtime.Frame {
    return .{
        .dt = v.config.dt,
        .input = .{ .delta = .{ .dx = dx, .dy = 0 } },
        .ui_owns_mouse = false,
        .paused = false,
        .pointer_locked = locked,
    };
}

test "the mouse turns the camera only while the runtime holds the pointer" {
    var cam: v.view.Camera = .{};

    look(&cam, lookFrame(100, false));
    try testing.expectEqual(@as(f32, 0), cam.yaw);

    look(&cam, lookFrame(100, true));
    try testing.expectApproxEqAbs(100 * mouse_sensitivity, cam.yaw, 1e-6);
}

test "a thrown stone is a dynamic body of stone travelling where it was aimed" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    const at = Vec3.init(0, 5, 0);
    const vel = Vec3.init(0, 0, -stone_speed);
    const id = try spawnStone(&world, at, vel);

    const body = world.get(id).?;
    try testing.expectEqual(v.Body.Kind.dynamic, body.kind);
    try testing.expect(body.pos.eqlApprox(at, 1e-5));
    try testing.expect(body.vel.eqlApprox(vel, 1e-5));
    try testing.expect(body.mass > 0);
    try testing.expect(!body.asleep);
}

test "a stone thrown at a brick wall craters it" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    const wall = try world.addBody(.static);
    {
        const body = world.get(wall).?;
        body.anchor_below = 0;
        _ = try body.fillBox(gpa, .init(0, 0, 0), .init(29, 29, 2), v.material.brick);
        try body.refresh(gpa);
        world.invalidateIndex();
    }
    const before = world.get(wall).?.grid.solid;

    const box = world.get(wall).?.worldAabb().?;
    const face = Vec3.init(
        (box.min.x + box.max.x) * 0.5,
        (box.min.y + box.max.y) * 0.5,
        box.max.z,
    );
    _ = try spawnStone(&world, face.add(.init(0, 0, 1.5)), .init(0, 0, -stone_speed));

    for (0..90) |_| _ = try world.step();

    try testing.expect(world.get(wall).?.grid.solid < before);
}

test "a stone lobbed gently leaves the wall alone" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    const wall = try world.addBody(.static);
    {
        const body = world.get(wall).?;
        body.anchor_below = 0;
        _ = try body.fillBox(gpa, .init(0, 0, 0), .init(29, 29, 2), v.material.brick);
        try body.refresh(gpa);
        world.invalidateIndex();
    }
    const before = world.get(wall).?.grid.solid;

    const box = world.get(wall).?.worldAabb().?;
    const face = Vec3.init(
        (box.min.x + box.max.x) * 0.5,
        (box.min.y + box.max.y) * 0.5,
        box.max.z,
    );
    _ = try spawnStone(&world, face.add(.init(0, 0, 1.5)), .init(0, 0, -1.0));

    for (0..90) |_| _ = try world.step();

    try testing.expectEqual(before, world.get(wall).?.grid.solid);
}

/// A frame with the beam trigger held or released, and the pointer held.
fn beamFrame(down: bool) runtime.Frame {
    var frame: runtime.Frame = .{
        .dt = v.config.dt,
        .input = .{},
        .ui_owns_mouse = false,
        .paused = false,
        .pointer_locked = true,
    };
    if (down) frame.input.keys.insert(.rmb);
    return frame;
}

/// A static brick wall, and a camera two metres from it looking straight at it.
fn beamWall(world: *v.World) !struct { id: v.Body.Id, cam: v.view.Camera } {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = 0;
    _ = try body.fillBox(world.gpa, .init(0, 0, 0), .init(29, 29, 2), v.material.brick);
    try body.refresh(world.gpa);
    world.invalidateIndex();

    const box = body.worldAabb().?;
    const cam: v.view.Camera = .{ .pos = .init(
        (box.min.x + box.max.x) * 0.5,
        (box.min.y + box.max.y) * 0.5,
        box.max.z + 2.0,
    ) };
    return .{ .id = id, .cam = cam };
}

test "the beam bores through what it is pointed at" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    const wall = try beamWall(&world);
    const before = world.get(wall.id).?.grid.solid;

    var player: Player = .{};
    player.fireBeam(&world, &wall.cam, beamFrame(true));

    try testing.expect(world.get(wall.id).?.grid.solid < before);
    try testing.expect(player.beam.?.connected);
}

test "the beam eats on its own interval, not once per frame" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    const wall = try beamWall(&world);

    var player: Player = .{};
    player.fireBeam(&world, &wall.cam, beamFrame(true));
    const after_first = world.get(wall.id).?.grid.solid;

    player.fireBeam(&world, &wall.cam, beamFrame(true));
    try testing.expectEqual(after_first, world.get(wall.id).?.grid.solid);
    try testing.expect(player.beam != null);
}

test "the beam cuts nothing while its trigger is up" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    const wall = try beamWall(&world);
    const before = world.get(wall.id).?.grid.solid;

    var player: Player = .{};
    player.fireBeam(&world, &wall.cam, beamFrame(false));

    try testing.expectEqual(before, world.get(wall.id).?.grid.solid);
    try testing.expect(player.beam == null);
}

test "a beam fired at the sky records its full range and cuts nothing" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    var cam: v.view.Camera = .{ .pos = .init(0, 40, 0) };
    cam.look(0, 1.4);

    var player: Player = .{};
    player.fireBeam(&world, &cam, beamFrame(true));

    const beam = player.beam.?;
    try testing.expect(!beam.connected);
    try testing.expectApproxEqAbs(beam_range, beam.to.sub(cam.pos).len(), 1e-3);
}
