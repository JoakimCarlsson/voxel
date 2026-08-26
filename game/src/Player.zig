//! The player: what the keys and the mouse mean, and what pulling either
//! trigger does.
//!
//! One entity, held in the game's `entities.Store` and carrying no body: the
//! camera is the player. `input` runs once per frame and `update` once per fixed
//! step; see `engine/src/runtime.zig` for the order.
//!
//! Units: metres and radians per second, scaled by the frame's real `dt`, so
//! movement is frame-rate independent.
//!
//! Controls: `WASD` move, `space`/`ctrl` up and down, `shift` faster, arrows or
//! held left mouse to look, `F` or right mouse to carve at the crosshair, `G` to
//! launch a grenade.
//!
//! Input arrives as the frame's `platform.Input` snapshot, so nothing here
//! knows which platform produced it.
//!
//! Shooting raycasts the world, which is legal from `input`; see
//! `engine/src/physics/query.zig`.
//!
//! Allocation: none. Thread safety: none.
const v = @import("voxel");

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

/// Colour of the debug arrow along the last shot, `0x00RRGGBB`.
pub const shot_ray_color: v.canvas.Color = 0xffd040;

/// Colour of the debug sphere around the last crater, `0x00RRGGBB`.
pub const shot_crater_color: v.canvas.Color = 0xff4040;

/// Where a launched grenade starts and which way it goes.
pub const Launch = struct {
    /// World position in metres.
    origin: Vec3,
    /// Unit direction.
    dir: Vec3,
};

/// Time left before the next shot is allowed, in seconds.
cooldown: f32 = 0,

/// Time left before the next grenade may be launched, in seconds.
launch_cooldown: f32 = 0,

/// Where the most recent shot carved, in world metres, or null before the
/// first. Kept only so `drawDebug` has something to draw.
last_shot: ?Vec3 = null,

/// The launch `input` recorded, consumed and cleared by the next `update`. Null
/// when the launch key was not held.
launch: ?Launch = null,

/// Apply one frame of input: move, look, shoot, then record a grenade launch.
///
/// Never allocates.
pub fn input(
    self: *Player,
    world: *v.World,
    cam: *v.view.Camera,
    frame: v.runtime.Frame,
) !void {
    move(cam, frame);
    look(cam, frame);
    self.shoot(world, cam, frame);
    self.aim(cam, frame);
}

/// Draw what the last shot did: a sphere at the crater it carved, and an arrow
/// from the eye to it.
///
/// Submitted every frame while a shot is remembered; see
/// `engine/src/render/DebugDraw.zig` for what the store does with it.
pub fn drawDebug(self: *const Player, cam: v.view.Camera, debug: *v.DebugDraw) void {
    const shot = self.last_shot orelse return;
    debug.arrow(cam.pos, shot, shot_ray_color);
    debug.sphere(shot, shot_radius, shot_crater_color);
}

/// Spend the launch cooldown and create the grenade `input` asked for.
///
///   store: where the projectile entity is created
///   dt:    the fixed step, `config.dt`
///
/// Clears the recorded launch whether or not it produced anything, so holding
/// the key fires at `Projectile.launch_interval`. A full entity budget drops the
/// grenade and is counted by the store. Never allocates.
pub fn update(self: *Player, store: *entities.Store, dt: f32) void {
    if (self.launch_cooldown > 0) self.launch_cooldown = @max(0, self.launch_cooldown - dt);
    defer self.launch = null;

    const shot = self.launch orelse return;
    if (self.launch_cooldown != 0) return;

    const id = store.create(.{ .projectile = .{ .vel = shot.dir.scale(Projectile.launch_speed) } }) orelse return;
    store.get(id).?.pos = shot.origin;
    self.launch_cooldown = Projectile.launch_interval;
}

/// Apply this frame's movement keys to `cam`.
///
/// 3.0 m/s, or 8.4 while shift is held, scaled by `frame.dt`.
fn move(cam: *v.view.Camera, frame: v.runtime.Frame) void {
    const in = frame.input;
    const units_per_sec: f32 = if (in.isDown(.shift)) 8.4 else 3.0;
    const speed: f32 = units_per_sec * frame.dt;
    var fwd: f32 = 0;
    var side: f32 = 0;
    var vert: f32 = 0;
    if (in.isDown(.w)) fwd += speed;
    if (in.isDown(.s)) fwd -= speed;
    if (in.isDown(.d)) side += speed;
    if (in.isDown(.a)) side -= speed;
    if (in.isDown(.space)) vert += speed;
    if (in.isDown(.control)) vert -= speed;
    if (fwd != 0 or side != 0 or vert != 0) cam.move(fwd, side, vert);
}

/// Apply this frame's look input to `cam`: the arrow keys at 1.8 rad/s, plus
/// the mouse while the left button is held and the overlay does not own the
/// pointer.
fn look(cam: *v.view.Camera, frame: v.runtime.Frame) void {
    const in = frame.input;
    const look_speed: f32 = 1.8 * frame.dt;
    var dyaw: f32 = 0;
    var dpitch: f32 = 0;
    if (in.isDown(.left)) dyaw -= look_speed;
    if (in.isDown(.right)) dyaw += look_speed;
    if (in.isDown(.up)) dpitch += look_speed;
    if (in.isDown(.down)) dpitch -= look_speed;

    if (in.isDown(.lmb) and !frame.ui_owns_mouse) {
        dyaw += in.delta.dx * 0.004;
        dpitch -= in.delta.dy * 0.004;
    }
    if (dyaw != 0 or dpitch != 0) cam.look(dyaw, dpitch);
}

/// Advance the cooldown and fire if the trigger is held and it has expired.
///
/// The shot is a `World.raycast` from the eye along the camera's forward axis,
/// out to `shot_range`; it carves a sphere of `shot_radius` centred 0.12 m past
/// the voxel it hit. A carve that removes voxels marks the body dirty and wakes
/// it, so the next `World.step` relabels it, and starts a `shoot_interval`
/// cooldown. A ray that hits nothing, or a carve that removes nothing, does
/// neither.
fn shoot(self: *Player, world: *v.World, cam: *v.view.Camera, frame: v.runtime.Frame) void {
    if (self.cooldown > 0) self.cooldown = @max(0, self.cooldown - frame.dt);
    if (self.cooldown != 0) return;
    if (!frame.input.isDown(.f) and !frame.input.isDown(.rmb)) return;

    const b = cam.basis();
    const hit = world.raycast(
        .{ .origin = cam.pos, .dir = b.forward, .max_distance = shot_range },
        .{},
    ) orelse return;

    const center = hit.point.add(b.forward.scale(0.12));
    if (world.carveSphere(center, shot_radius) > 0) {
        self.cooldown = shoot_interval;
        self.last_shot = center;
    }
}

/// Record a grenade launch along the camera's forward axis while `G` is held,
/// starting 0.4 m ahead of the eye.
fn aim(self: *Player, cam: *v.view.Camera, frame: v.runtime.Frame) void {
    if (!frame.input.isDown(.g)) return;
    const b = cam.basis();
    self.launch = .{ .origin = cam.pos.add(b.forward.scale(0.4)), .dir = b.forward };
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
fn stepsBetweenLaunches(store: *entities.Store, limit: u32) !u32 {
    var player: Player = .{};
    var first: ?u32 = null;
    for (0..limit) |step| {
        player.launch = .{ .origin = Vec3.zero, .dir = Vec3.init(0, 0, -1) };
        const before = store.count();
        player.update(store, v.config.dt);
        if (store.count() == before) continue;
        if (first) |launched_at| return @as(u32, @intCast(step)) - launched_at;
        first = @intCast(step);
    }
    return error.NeverLaunchedTwice;
}

test "the shot ray from the starting camera reaches the site and carves it" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();
    const site = (try @import("yard.zig").yard(&world)).tower;
    _ = try world.step();

    const cam = @import("options.zig").interactive_camera;
    const hit = world.raycast(
        .{ .origin = cam.pos, .dir = cam.basis().forward, .max_distance = shot_range },
        .{},
    ).?;
    try testing.expect(hit.body.eql(site));
    try testing.expect(hit.distance < shot_range);
    try testing.expect(hit.voxel != null);

    const center = hit.point.add(cam.basis().forward.scale(0.12));
    try testing.expect(world.carveSphere(center, shot_radius) > 0);
}

test "holding the launch key fires at the projectile's launch interval" {
    const gpa = testing.allocator;
    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    const gap = try stepsBetweenLaunches(&store, 200);
    try testing.expectApproxEqAbs(
        Projectile.launch_interval,
        @as(f32, @floatFromInt(gap)) * v.config.dt,
        2 * v.config.dt,
    );
}

test "a launch is consumed even when the cooldown refuses it" {
    const gpa = testing.allocator;
    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var player: Player = .{};
    player.launch = .{ .origin = Vec3.zero, .dir = Vec3.init(0, 0, -1) };
    player.update(&store, v.config.dt);
    try testing.expectEqual(@as(u32, 1), store.count());
    try testing.expect(player.launch == null);

    player.update(&store, v.config.dt);
    try testing.expectEqual(@as(u32, 1), store.count());
}

test "a launched grenade starts where the player aimed" {
    const gpa = testing.allocator;
    var store = try entities.Store.init(gpa);
    defer store.deinit(gpa);

    var player: Player = .{};
    const origin = Vec3.init(1, 2, 3);
    player.launch = .{ .origin = origin, .dir = Vec3.init(0, 0, -1) };
    player.update(&store, v.config.dt);

    var it = store.iterator();
    const e = it.next().?;
    try testing.expect(e.ptr.pos.eqlApprox(origin, 1e-6));
    try testing.expectApproxEqAbs(-Projectile.launch_speed, e.ptr.payload.projectile.vel.z, 1e-4);
}
