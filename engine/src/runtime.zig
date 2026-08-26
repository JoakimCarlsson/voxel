//! The interactive frame loop.
//!
//! `run` owns the window, the device, the fixed timestep, the profiling window
//! and the debug overlay, and calls a game type for the rest.
//!
//! Windows only. `root.zig` exposes this as `void` elsewhere, the same way it
//! does `window`.
//!
//! # The game type
//!
//! `run` is generic over its `Game` parameter, which must declare five public
//! methods. They are resolved at compile time, so a missing or misspelled one is
//! a compile error rather than a silent no-op.
//!
//!     setup(*Game, *World) !void
//!         Called once, before the first frame, on a world with no bodies.
//!
//!     input(*Game, *World, *view.Camera, Frame) !void
//!         Called once per frame, before any `World.step`. May move the camera
//!         and edit voxels. Runs while paused.
//!
//!     update(*Game, *World, f32) !void
//!         Called once per fixed step, immediately before that step. The `f32`
//!         is always `config.dt`. This is where entity update belongs: it runs
//!         at the simulation rate rather than the frame rate, and outside every
//!         `World.step` phase, so it may edit voxels and move bodies.
//!
//!     postStep(*Game, *World) !void
//!         Called once per fixed step, immediately after that step, for the
//!         bookkeeping a step forces: a body destroyed by collapse or absorbed
//!         by debris, and the entities that were pointing at it.
//!
//!     drawUi(*Game, *canvas.Canvas) void
//!         Called once per frame at window resolution, before the overlay. The
//!         canvas is premultiplied; see `Layer`.
//!
//! An unwanted hook still has to be declared; an empty body costs nothing.
//!
//! # Frame order
//!
//!   1. input        the game reads keys and edits the world
//!   2. simulate     zero or more times: `update`, `World.step`, `postStep`,
//!                   see the timestep below
//!   3. scene        pack the world for the device
//!   4. ui           `drawUi`, then the overlay
//!   5. draw         raymarch and composite
//!
//! A paused frame runs no step, so neither `update` nor `postStep` runs on one.
//!
//! # Timestep
//!
//! Real time accrues in an accumulator and is spent one whole `config.dt` at a
//! time, so the frame rate decides how many steps run and never how big they
//! are. After the step loop the accumulator holds only the unspent remainder,
//! always in `[0, config.dt)`.
//!
//! Steps owed beyond `max_steps_per_frame` leave the accumulator without being
//! run, so an overloaded machine runs slow instead of accumulating a debt. Time
//! spent paused is not owed to the solver at all: the accumulator is zeroed.
//!
//! The scene is drawn `accumulator` seconds ahead of the last step, via
//! `Scene.render_lag`, so a frame that ran no step still shows motion.
//!
//! Allocation: `World.init`, `Scene` and `Layer` allocate; the loop body does
//! not, except through the game's own hooks.
//!
//! Thread safety: none.
const std = @import("std");
const config = @import("core/config.zig");
const profile = @import("core/profile.zig");
const canvas_mod = @import("ui/canvas.zig");
const overlay_mod = @import("ui/overlay.zig");
const ui_mod = @import("ui/ui.zig");
const view = @import("render/view.zig");
const window_mod = @import("platform/window.zig");
const Gpu = @import("render/Gpu.zig");
const Layer = @import("render/Layer.zig");
const Scene = @import("render/Scene.zig");
const World = @import("World.zig");

const Window = window_mod.Window;
const Key = window_mod.Key;

// -- fixed timestep ----------------------------------------------------------

/// Longest real interval one frame may contribute to the accumulator, in
/// seconds. Anything above this is discarded, so a single long frame cannot
/// become a burst of steps.
pub const max_frame_time: f32 = 0.25;

/// Fixed steps one frame may run. Worst-case frame cost is this times
/// `World.step`; raising it lets a slow frame multiply its own cost.
///
/// Steps owed beyond this are dropped, not carried, so a machine that cannot
/// keep up runs slow rather than falling further behind every frame.
pub const max_steps_per_frame: u32 = 4;

/// What the runtime opens and how it presents. Everything here is a property of
/// the window and the device; none of it is game-specific.
pub const Config = struct {
    title: [:0]const u8 = "voxel",
    window_w: i32 = 1280,
    window_h: i32 = 720,
    /// Client resolution is divided by this to get the render target. The
    /// overlay cycles it from 1 to 4.
    render_scale: u32 = 2,
    /// Overlay pixel scale. 0 derives one from the window height, so the panel
    /// is readable on a high-DPI display without being enormous on a small one.
    ui_scale: u32 = 0,
    /// Wait for vertical blank when presenting. Off measures the renderer
    /// rather than the display.
    vsync: bool = true,
    /// Where the camera starts. Game-owned: the engine has no opinion about
    /// where a scene is best viewed from.
    camera: view.Camera = .{},
};

/// One frame's input, handed to the game so it never touches the `Window`.
pub const Frame = struct {
    /// Real seconds since the previous frame, already clamped to
    /// `max_frame_time`. Scale anything per-frame by this, never by a constant.
    dt: f32,
    /// Held-key and mouse queries: `win.isDown(Key.w)`, `win.mouseDelta()`.
    win: *Window,
    /// Where the centre pixel's ray hit, or null. One frame behind the world
    /// being built -- see AGENTS.md invariant 13.
    pick: ?view.Pick,
    /// True while the pointer is over an overlay widget. Ignore look and click
    /// input when set, or dragging a checkbox also swings the camera.
    ui_owns_mouse: bool,
    /// Whether the simulation is paused. The game still gets input, so the
    /// camera can be flown around a frozen scene.
    paused: bool,
};

/// Open a window and run until it closes.
///
/// Errors: whatever `Gpu.open`, `World.step` or the game's hooks return. A
/// renderer failure is described on the way out.
pub fn run(
    comptime Game: type,
    game: *Game,
    gpa: std.mem.Allocator,
    io: std.Io,
    cfg: Config,
) !void {
    var world = try World.init(gpa);
    defer world.deinit();
    try world.useThreads(io, World.workerCount(0));
    try game.setup(&world);

    var win = try Window.open(cfg.title.ptr, cfg.window_w, cfg.window_h);
    defer win.close();

    const handles = win.handles();
    var gpu = Gpu.open(gpa, .{
        .surface = .{ .hinstance = handles.hinstance, .hwnd = handles.hwnd },
        .vsync = cfg.vsync,
    }) catch |err| return reportGpuError(err);
    defer gpu.close();

    var scene = Scene.init(gpa);
    defer scene.deinit();

    var layer = Layer.init(gpa);
    defer layer.deinit();

    var render_scale: u32 = cfg.render_scale;
    var cam: view.Camera = cfg.camera;
    var settings: view.Settings = .default;

    var ui: ui_mod.Ui = .{};
    var overlay: overlay_mod.State = .{};
    var overlay_edge = false;
    var prev_mouse_down = false;

    log("renderer      {s}", .{gpu.deviceName()});

    var paused = false;
    var pause_edge = false;
    var frame: u64 = 0;
    var title_timer: u32 = 0;

    var accumulator: f32 = 0;
    var prev_time = std.Io.Timestamp.now(io, .awake).nanoseconds;

    profile.beginRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
    var window_frames: u32 = 0;

    while (win.pump()) {
        if (win.isDown(Key.escape)) break;
        const frame_start = std.Io.Timestamp.now(io, .awake).nanoseconds;
        const frame_zone = profile.begin(.frame);

        const real_dt = @min(
            @as(f32, @floatFromInt(frame_start - prev_time)) / 1e9,
            max_frame_time,
        );
        prev_time = frame_start;

        const client = win.clientSize() orelse Window.Size{
            .w = @intCast(cfg.window_w),
            .h = @intCast(cfg.window_h),
        };
        const render_w = @max(160, client.w / render_scale);
        const render_h = @max(90, client.h / render_scale);

        win.setPointerSpace(client.w, client.h);

        const mouse = win.mousePos();
        const mouse_down = win.isDown(Key.lbutton);
        const ui_input: ui_mod.Input = .{
            .x = if (mouse) |m| m.x else -1,
            .y = if (mouse) |m| m.y else -1,
            .down = mouse_down,
            .prev_down = prev_mouse_down,
        };
        prev_mouse_down = mouse_down;

        if (win.isDown(Key.f1)) {
            if (!overlay_edge) overlay.visible = !overlay.visible;
            overlay_edge = true;
        } else overlay_edge = false;

        if (win.isDown(Key.p)) {
            if (!pause_edge) paused = !paused;
            pause_edge = true;
        } else pause_edge = false;

        const ui_owns_mouse = overlay.visible and ui.hot != 0;

        try game.input(&world, &cam, .{
            .dt = real_dt,
            .win = &win,
            .pick = gpu.pick,
            .ui_owns_mouse = ui_owns_mouse,
            .paused = paused,
        });

        if (paused) {
            accumulator = 0;
        } else {
            accumulator += real_dt;

            const owed: u32 = @intFromFloat(accumulator / config.dt);
            accumulator -= @as(f32, @floatFromInt(owed)) * config.dt;
            const steps = @min(owed, max_steps_per_frame);
            for (0..steps) |_| {
                try game.update(&world, config.dt);
                _ = try world.step();
                try game.postStep(&world);
                frame += 1;
            }
        }

        scene.render_lag = accumulator;
        _ = try scene.update(&world);

        try layer.resize(client.w, client.h);
        layer.clear();
        var target = layer.canvasFor();
        game.drawUi(&target);
        if (overlay.visible) {
            ui.theme.scale = @intCast(if (cfg.ui_scale > 0)
                cfg.ui_scale
            else
                std.math.clamp(client.h / 700, 1, 3));
            ui.beginFrame(target, ui_input);
            overlay_mod.draw(&ui, &overlay, &settings, &world, paused, .{
                .render_w = render_w,
                .render_h = render_h,
                .client_w = client.w,
                .client_h = client.h,
                .scale = &render_scale,
                .device = gpu.deviceName(),
            });
            ui.endFrame();
        }

        _ = gpu.draw(&scene, cam, settings, render_w, render_h, &layer) catch |err| {
            return reportGpuError(err);
        };

        frame_zone.end();

        const now = std.Io.Timestamp.now(io, .awake).nanoseconds;
        overlay.pushFrameTime(@as(f32, @floatFromInt(now - frame_start)) / 1e6);

        window_frames += 1;
        if (window_frames >= 20) {
            window_frames = 0;
            profile.roll(now);
        }

        title_timer += 1;
        if (title_timer >= 15) {
            title_timer = 0;
            var buf: [256]u8 = undefined;
            const s = world.last;
            const title: [:0]const u8 = std.fmt.bufPrintZ(
                &buf,
                "{s} | frame {d} | bodies {d} ({d} dynamic, {d} awake) | contacts {d}{s}",
                .{ cfg.title, frame, s.bodies, s.dynamic, s.awake, s.contacts, if (paused) " | PAUSED" else "" },
            ) catch cfg.title;
            win.setTitle(title.ptr);
        }
    }
    profile.endRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
}

/// Turn a renderer failure into a message that says what to do about it.
pub fn reportGpuError(err: anyerror) anyerror {
    var buf: [256]u8 = undefined;
    log("renderer: {s}", .{Gpu.describeError(err, &buf)});
    if (err == error.VulkanLoaderMissing) {
        log("  no Vulkan loader found. Install your GPU vendor's driver.", .{});
    }
    return err;
}

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}
