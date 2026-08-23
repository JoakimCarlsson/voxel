//! The player: what the keys and the mouse mean, and what pulling the trigger
//! does.
//!
//! Units: metres and radians per second, scaled by the frame's real `dt`, so
//! movement is frame-rate independent.
//!
//! Controls: `WASD` move, `space`/`ctrl` up and down, `shift` faster, arrows or
//! held left mouse to look, `F` or right mouse to shoot.
//!
//! Allocation: none. Thread safety: none.
const std = @import("std");
const v = @import("voxel");

const Key = v.window.Key;

const Player = @This();

/// Seconds between shots while fire is held.
pub const shoot_interval: f32 = 0.1;

/// Radius of one shot's carve, in metres.
pub const shot_radius: f32 = 0.3;

/// Longest shot that connects, in metres. Past this the trigger does nothing.
pub const shot_range: f32 = 100.0;

/// Time left before the next shot is allowed, in seconds.
cooldown: f32 = 0,

/// Apply one frame of input: move, look, then shoot.
///
/// Consumes the frame's accumulated mouse delta whether or not it is used, so
/// this must be called exactly once per frame. Never allocates.
pub fn input(
    self: *Player,
    world: *v.World,
    cam: *v.view.Camera,
    frame: v.runtime.Frame,
) !void {
    move(cam, frame);
    look(cam, frame);
    self.shoot(world, cam, frame);
}

/// Apply this frame's movement keys to `cam`.
///
/// 3.0 m/s, or 8.4 while shift is held, scaled by `frame.dt`.
fn move(cam: *v.view.Camera, frame: v.runtime.Frame) void {
    const win = frame.win;
    const units_per_sec: f32 = if (win.isDown(Key.shift)) 8.4 else 3.0;
    const speed: f32 = units_per_sec * frame.dt;
    var fwd: f32 = 0;
    var side: f32 = 0;
    var vert: f32 = 0;
    if (win.isDown(Key.w)) fwd += speed;
    if (win.isDown(Key.s)) fwd -= speed;
    if (win.isDown(Key.d)) side += speed;
    if (win.isDown(Key.a)) side -= speed;
    if (win.isDown(Key.space)) vert += speed;
    if (win.isDown(Key.control)) vert -= speed;
    if (fwd != 0 or side != 0 or vert != 0) cam.move(fwd, side, vert);
}

/// Apply this frame's look input to `cam`: the arrow keys at 1.8 rad/s, plus
/// the mouse while the left button is held and the overlay does not own the
/// pointer.
///
/// Consumes the window's accumulated mouse delta on every call, used or not, so
/// a frame that skipped the read would apply the banked motion as a jump.
fn look(cam: *v.view.Camera, frame: v.runtime.Frame) void {
    const win = frame.win;
    const look_speed: f32 = 1.8 * frame.dt;
    var dyaw: f32 = 0;
    var dpitch: f32 = 0;
    if (win.isDown(Key.left)) dyaw -= look_speed;
    if (win.isDown(Key.right)) dyaw += look_speed;
    if (win.isDown(Key.up)) dpitch += look_speed;
    if (win.isDown(Key.down)) dpitch -= look_speed;

    const md = win.mouseDelta();
    if (win.isDown(Key.lbutton) and !frame.ui_owns_mouse) {
        dyaw += md.dx * 0.004;
        dpitch -= md.dy * 0.004;
    }
    if (dyaw != 0 or dpitch != 0) cam.look(dyaw, dpitch);
}

/// Advance the cooldown and fire if the trigger is held and it has expired.
///
/// Carves a sphere of `shot_radius` centred 0.12 m past the pick point, so it
/// bites into the surface instead of grazing it. A carve that removes voxels
/// marks the body dirty and wakes it, so the next `World.step` relabels it, and
/// starts a `shoot_interval` cooldown. A pick beyond `shot_range`, or one that
/// removes nothing, does neither.
fn shoot(self: *Player, world: *v.World, cam: *v.view.Camera, frame: v.runtime.Frame) void {
    const win = frame.win;
    if (self.cooldown > 0) self.cooldown = @max(0, self.cooldown - frame.dt);
    if (self.cooldown != 0) return;
    if (!win.isDown(Key.f) and !win.isDown(Key.rbutton)) return;

    const p = frame.pick orelse return;
    if (p.t > shot_range) return;

    const b = cam.basis();
    const center = p.point(cam.*).add(b.forward.scale(0.12));
    if (world.carveSphere(center, shot_radius) > 0) {
        self.cooldown = shoot_interval;
    }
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
