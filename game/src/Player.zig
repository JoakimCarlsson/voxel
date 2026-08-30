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
//! Controls: `WASD` walk, `shift` run, `space` jump, mouse or arrows to look.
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

/// The body the player walks with, or null before `spawn`. An entity created
/// without one still updates; it simply does not move.
character: ?v.Character = null,

/// What `input` asked the character to do, applied by the next `update`.
wish: v.Character.Wish = .{},

/// True while the jump key is held, so one press jumps once.
jump_edge: bool = false,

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

/// Apply one frame of input: point the camera at the eye, look, and record
/// where to walk.
///
/// Moves nothing. Walking is a wish the fixed step consumes, so a fast frame
/// rate does not walk further than a slow one. Never allocates.
pub fn input(self: *Player, cam: *v.view.Camera, frame: runtime.Frame) void {
    if (self.eye()) |at| cam.pos = at;
    look(cam, frame);
    self.wishFrom(cam, frame);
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
