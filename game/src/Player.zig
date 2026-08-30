//! The player: what the keys and the mouse mean, and what pulling either
//! trigger does.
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
//! left mouse or `F` to carve at the crosshair, `G` to launch a grenade.
//!
//! Looking is free: the runtime holds the pointer while the game has it, and
//! releases it whenever the overlay is up, the simulation is paused or the
//! window loses focus. `Frame.pointer_locked` says which, and the mouse is read
//! only when it is set.
//!
//! Every query the player issues ignores its own body. The eye sits inside the
//! character's voxels, so a shot fired without that filter hits the player at
//! zero range and carves their own head.
//!
//! Allocation: `spawn` only. Thread safety: none.
const v = @import("engine");
const runtime = @import("runtime");

const entities = @import("entities.zig");
const Projectile = @import("Projectile.zig");

const Vec3 = v.math.Vec3;

const Player = @This();

/// Seconds between shots while fire is held.
pub const shoot_interval: f32 = 0.1;

/// Radius of one shot's carve, in metres.
pub const shot_radius: f32 = 0.3;

/// Longest shot that connects, in metres. Past this the trigger does nothing.
pub const shot_range: f32 = 100.0;

/// Walking speed, in metres per second.
pub const walk_speed: f32 = 3.0;

/// Speed while the run key is held, in metres per second.
pub const run_speed: f32 = 6.0;

/// Upward speed a jump starts with, in metres per second. Clears about 1 m
/// under `config.gravity`, which is three times the character's step height.
pub const jump_speed: f32 = 4.5;

/// Radians of turn per pixel of mouse movement.
pub const mouse_sensitivity: f32 = 0.0025;

/// Where a launched grenade starts and which way it goes.
pub const Launch = struct {
    /// World position in metres.
    origin: Vec3,
    /// Unit direction.
    dir: Vec3,
};

/// The body the player walks with, or null before `spawn`. An entity created
/// without one still updates; it simply does not move.
character: ?v.Character = null,

/// Time left before the next shot is allowed, in seconds.
cooldown: f32 = 0,

/// Time left before the next grenade may be launched, in seconds.
launch_cooldown: f32 = 0,

/// The launch `input` recorded, consumed and cleared by the next `update`. Null
/// when the launch key was not held.
launch: ?Launch = null,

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

/// Apply one frame of input: look, record where to walk, shoot, then record a
/// grenade launch.
///
/// Moves nothing. Walking is a wish the fixed step consumes, so a fast frame
/// rate does not walk further than a slow one.
///
/// Never allocates.
pub fn input(
    self: *Player,
    world: *v.World,
    cam: *v.view.Camera,
    frame: runtime.Frame,
) !void {
    if (self.eye()) |at| cam.pos = at;
    look(cam, frame);
    self.wishFrom(cam, frame);
    self.shoot(world, cam, frame);
    self.aim(cam, frame);
}

/// Walk the character, then spend the launch cooldown and create the grenade
/// `input` asked for.
///
///   world: swept by the character and carved by the grenade; no step is running
///   dt:    the fixed step, `config.dt`
///
/// Clears the recorded launch whether or not it produced anything, so holding
/// the key fires at `Projectile.launch_interval`. A full entity budget drops the
/// grenade and is counted by the store. Never allocates.
pub fn update(self: *Player, store: *entities.Store, world: *v.World, dt: f32) void {
    if (self.character) |*c| {
        c.step(world, self.wish, dt);
        self.wish.jump = false;
    }

    if (self.launch_cooldown > 0) self.launch_cooldown = @max(0, self.launch_cooldown - dt);
    defer self.launch = null;

    const shot = self.launch orelse return;
    if (self.launch_cooldown != 0) return;

    const id = store.create(.{ .projectile = .{
        .vel = shot.dir.scale(Projectile.launch_speed),
        .ignore = self.bodyId(),
    } }) orelse return;
    store.get(id).?.pos = shot.origin;
    self.launch_cooldown = Projectile.launch_interval;
}

/// Where the player's eye is, or null before `spawn`.
pub fn eye(self: *const Player) ?Vec3 {
    const c = self.character orelse return null;
    return c.eye();
}

/// The player's body, or `.none` before `spawn`.
pub fn bodyId(self: *const Player) v.Body.Id {
    const c = self.character orelse return .none;
    return c.body;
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

/// Advance the cooldown and fire if the trigger is held and it has expired.
///
/// Fires on left mouse or `F`. The shot is a `World.raycast` from the eye along
/// the camera's forward axis,
/// out to `shot_range`, ignoring the player's own body; it carves a sphere of
/// `shot_radius` centred 0.12 m past the voxel it hit. A carve that removes
/// voxels marks the body dirty and wakes it, so the next `World.step` relabels
/// it, and starts a `shoot_interval` cooldown. A ray that hits nothing, or a
/// carve that removes nothing, does neither.
fn shoot(self: *Player, world: *v.World, cam: *v.view.Camera, frame: runtime.Frame) void {
    if (self.cooldown > 0) self.cooldown = @max(0, self.cooldown - frame.dt);
    if (self.cooldown != 0) return;
    if (!firing(frame)) return;

    const b = cam.basis();
    const hit = world.raycast(
        .{ .origin = cam.pos, .dir = b.forward, .max_distance = shot_range },
        .{ .ignore = self.bodyId() },
    ) orelse return;

    const center = hit.point.add(b.forward.scale(0.12));
    if (world.carveSphere(center, shot_radius) > 0) self.cooldown = shoot_interval;
}

/// Record a grenade launch along the camera's forward axis while `G` is held,
/// starting 0.4 m ahead of the eye.
fn aim(self: *Player, cam: *v.view.Camera, frame: runtime.Frame) void {
    if (!frame.input.isDown(.g)) return;
    const b = cam.basis();
    self.launch = .{ .origin = cam.pos.add(b.forward.scale(0.4)), .dir = b.forward };
}

/// Whether the fire trigger is held.
///
/// The mouse half counts only while the runtime holds the pointer, so a click
/// aimed at an overlay widget does not also pull the trigger behind it. The key
/// half always counts, which is what leaves the overlay usable.
fn firing(frame: runtime.Frame) bool {
    if (frame.input.isDown(.f)) return true;
    return frame.pointer_locked and frame.input.isDown(.lmb);
}

/// A small crosshair, so it is obvious where a shot will land. Drawn at native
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

/// Fixed steps between the first and second grenade, with the launch key held
/// down throughout. Asserts both launches happen inside `limit` steps.
fn stepsBetweenLaunches(store: *entities.Store, world: *v.World, limit: u32) !u32 {
    var player: Player = .{};
    var first: ?u32 = null;
    for (0..limit) |step| {
        player.launch = .{ .origin = Vec3.zero, .dir = Vec3.init(0, 0, -1) };
        const before = store.count();
        player.update(store, world, v.config.dt);
        if (store.count() == before) continue;
        if (first) |launched_at| return @as(u32, @intCast(step)) - launched_at;
        first = @intCast(step);
    }
    return error.NeverLaunchedTwice;
}

test "the shot ray from the player's eye reaches the room and carves it" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    const room = try @import("scenes.zig").room(&world);
    _ = try world.step();

    var player: Player = .{};
    _ = try player.spawn(&world, @import("options.zig").player_spawn);

    var cam = @import("options.zig").interactive_camera;
    cam.pos = player.eye().?;
    const hit = world.raycast(
        .{ .origin = cam.pos, .dir = cam.basis().forward, .max_distance = shot_range },
        .{ .ignore = player.bodyId() },
    ).?;
    try testing.expect(hit.body.eql(room));
    try testing.expect(hit.distance < shot_range);
    try testing.expect(hit.voxel != null);

    const center = hit.point.add(cam.basis().forward.scale(0.12));
    try testing.expect(world.carveSphere(center, shot_radius) > 0);
}

test "a shot from inside the character does not hit the character" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    _ = try @import("scenes.zig").room(&world);
    _ = try world.step();

    var player: Player = .{};
    const body = try player.spawn(&world, @import("options.zig").player_spawn);

    var cam = @import("options.zig").interactive_camera;
    cam.pos = player.eye().?;
    const hit = world.raycast(
        .{ .origin = cam.pos, .dir = cam.basis().forward, .max_distance = shot_range },
        .{ .ignore = player.bodyId() },
    ).?;
    try testing.expect(!hit.body.eql(body));
}

test "the player spawns standing on the ground and stays there" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    _ = try @import("scenes.zig").room(&world);
    _ = try world.step();

    var player: Player = .{};
    _ = try player.spawn(&world, @import("options.zig").player_spawn);
    try testing.expect(player.character.?.onGround());

    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);
    const settled = player.character.?.pos;

    for (0..60) |_| {
        player.update(&store, &world, v.config.dt);
        _ = try world.step();
    }

    try testing.expect(player.character.?.onGround());
    try testing.expect(player.character.?.pos.eqlApprox(settled, v.config.voxel_size));
}

test "holding the launch key fires at the projectile's launch interval" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    const gap = try stepsBetweenLaunches(&store, &world, 200);
    try testing.expectApproxEqAbs(
        Projectile.launch_interval,
        @as(f32, @floatFromInt(gap)) * v.config.dt,
        2 * v.config.dt,
    );
}

test "a launch is consumed even when the cooldown refuses it" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var player: Player = .{};
    player.launch = .{ .origin = Vec3.init(1, 2, 3), .dir = Vec3.init(0, 0, -1) };
    player.update(&store, &world, v.config.dt);
    try testing.expectEqual(@as(u32, 1), store.count());
    try testing.expect(player.launch == null);

    player.update(&store, &world, v.config.dt);
    try testing.expectEqual(@as(u32, 1), store.count());
}

test "a launched grenade starts where the player aimed" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var player: Player = .{};
    const origin = Vec3.init(1, 2, 3);
    player.launch = .{ .origin = origin, .dir = Vec3.init(0, 0, -1) };
    player.update(&store, &world, v.config.dt);

    var it = store.iterator();
    const e = it.next().?;
    try testing.expect(e.ptr.pos.eqlApprox(origin, 1e-6));
    try testing.expectApproxEqAbs(-Projectile.launch_speed, e.ptr.payload.projectile.vel.z, 1e-4);
}

test "a player with no character still updates and simply does not move" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var player: Player = .{};
    player.update(&store, &world, v.config.dt);
    try testing.expect(player.eye() == null);
    try testing.expect(player.bodyId().isNone());
}

test "the player can walk in through the demo house's front door" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    _ = try @import("scenes.zig").room(&world);
    _ = try world.step();

    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var player: Player = .{};
    _ = try player.spawn(&world, @import("options.zig").player_spawn);
    const start_z = player.character.?.pos.z;

    var cam = @import("options.zig").interactive_camera;
    const forward = Vec3.init(cam.basis().forward.x, 0, cam.basis().forward.z).normalize();
    player.wish = .{ .move = forward.scale(walk_speed) };

    for (0..150) |_| {
        player.update(&store, &world, v.config.dt);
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

test "firing takes the key always and the left button only while the pointer is held" {
    var key_only = lookFrame(0, false);
    key_only.input.keys.insert(.f);
    try testing.expect(firing(key_only));

    var click_released = lookFrame(0, false);
    click_released.input.keys.insert(.lmb);
    try testing.expect(!firing(click_released));

    var click_locked = lookFrame(0, true);
    click_locked.input.keys.insert(.lmb);
    try testing.expect(firing(click_locked));

    try testing.expect(!firing(lookFrame(0, true)));
}
