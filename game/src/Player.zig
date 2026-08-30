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
//! left mouse to throw a stone.
//!
//! Looking is free: the runtime holds the pointer while the game has it, and
//! releases it whenever the overlay is up, the simulation is paused or the
//! window loses focus. `Frame.pointer_locked` says which, and the mouse is read
//! only when it is set.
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

/// The body the player walks with, or null before `spawn`. An entity created
/// without one still updates; it simply does not move.
character: ?v.Character = null,

/// What `input` asked the character to do, applied by the next `update`.
wish: v.Character.Wish = .{},

/// True while the jump key is held, so one press jumps once.
jump_edge: bool = false,

/// Seconds left before the next stone may be thrown.
cooldown: f32 = 0,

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
/// walk, and throw a stone if the trigger is down.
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
