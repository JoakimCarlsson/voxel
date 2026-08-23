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

const Player = @This();

/// Seconds between shots while fire is held.
pub const shoot_interval: f32 = 0.1;

/// Radius of one shot's carve, in metres.
pub const shot_radius: f32 = 0.3;

/// Longest shot that connects, in metres. Past this the trigger does nothing.
pub const shot_range: f32 = 100.0;

/// Time left before the next shot is allowed, in seconds.
cooldown: f32 = 0,

/// Apply one frame of input.
///
/// Moves and rotates `cam`, and carves a sphere of `shot_radius` at the pick
/// point when fire is held and `cooldown` has expired. A carve marks the hit
/// body dirty and wakes it, so the next `World.step` relabels it.
///
/// Consumes the frame's accumulated mouse delta whether or not it is used, so
/// this must be called exactly once per frame. Never allocates.
pub fn input(
    self: *Player,
    world: *v.World,
    cam: *v.view.Camera,
    frame: v.runtime.Frame,
) !void {
    const Key = v.window.Key;
    const win = frame.win;

    // -- move ----------------------------------------------------------------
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

    // -- look ----------------------------------------------------------------
    const look_speed: f32 = 1.8 * frame.dt;
    var dyaw: f32 = 0;
    var dpitch: f32 = 0;
    if (win.isDown(Key.left)) dyaw -= look_speed;
    if (win.isDown(Key.right)) dyaw += look_speed;
    if (win.isDown(Key.up)) dpitch += look_speed;
    if (win.isDown(Key.down)) dpitch -= look_speed;

    // Read the delta every frame whether or not it is used: it is accumulated
    // since the last read, so skipping a frame would bank the motion and apply
    // it as a jump the next time the button goes down.
    const md = win.mouseDelta();
    if (win.isDown(Key.lbutton) and !frame.ui_owns_mouse) {
        dyaw += md.dx * 0.004;
        dpitch -= md.dy * 0.004;
    }
    if (dyaw != 0 or dpitch != 0) cam.look(dyaw, dpitch);

    // -- shoot ---------------------------------------------------------------
    if (self.cooldown > 0) self.cooldown = @max(0, self.cooldown - frame.dt);
    if (self.cooldown == 0 and (win.isDown(Key.f) or win.isDown(Key.rbutton))) {
        if (frame.pick) |p| {
            if (p.t <= shot_range) {
                // Carve slightly past the impact point so the sphere bites into
                // the surface instead of grazing it.
                const b = cam.basis();
                const center = p.point(cam.*).add(b.forward.scale(0.12));
                if (world.carveSphere(center, shot_radius) > 0) {
                    self.cooldown = shoot_interval;
                }
            }
        }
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
