//! The frame loop.
//!
//! `run` owns the platform, the renderer, the fixed timestep, the profiling
//! window, the debug overlay and the debug-draw store, and calls a game type
//! for the rest.
//!
//! Portable: the platform and the renderer are comptime parameters, so this
//! module builds on every target. `native` is the Win32 window and the Vulkan
//! renderer where those exist and falls back to `headless` where they do not.
//!
//! # Backends
//!
//! `run` takes a `Backend`, which names one platform type and one renderer
//! type. Both are comptime, so a backend missing a method is a compile error.
//! The two interfaces are in `platform/platform.zig` and
//! `render/renderer.zig`; both must stay comptime, per AGENTS.md invariant 23.
//!
//!     runtime.run(.native, Demo, &demo, gpa, io, cfg)     a window
//!     runtime.run(.headless, Demo, &demo, gpa, io, cfg)   no window, no driver
//!
//! # The game type
//!
//! `run` is generic over its `Game` parameter, which must declare seven public
//! methods. They are resolved at compile time, so a missing or misspelled one is
//! a compile error rather than a silent no-op.
//!
//!     setup(*Game, *World) !void
//!         Called once, before the first frame, on a world with no bodies.
//!
//!     input(*Game, *World, Frame) !void
//!         Called once per frame, before any `World.step`. May move the game's
//!         cameras and edit voxels. Runs while paused.
//!
//!     cameras(*Game) []const view.Camera
//!         Called once per frame, after `input`. The cameras to render, in
//!         submission order; the last one is what reaches the window. Must
//!         return at least one. Views past `max_views` are dropped.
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
//!     drawDebug(*Game, *World, *DebugDraw) void
//!         Called once per frame on an empty store. Submissions are drawn over
//!         the scene and dropped; see `render/DebugDraw.zig`.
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
//!   4. ui           `drawUi`, the overlay, then `drawDebug` projected over both
//!   5. draw         raymarch every submitted view and composite the last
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
//! Allocation: `World.init`, `Scene`, `Layer` and `DebugDraw` allocate; the loop
//! body does not, except through the game's own hooks.
//!
//! # Over 400 lines
//!
//! Most of it is the contract above and the tests below. The loop body is one
//! ordered sequence sharing the frame's locals; `docs/architecture.md` lists
//! its phases.
//!
//! Thread safety: none.
const std = @import("std");
const builtin = @import("builtin");
const config = @import("core/config.zig");
const profile = @import("core/profile.zig");
const canvas_mod = @import("ui/canvas.zig");
const overlay_mod = @import("ui/overlay.zig");
const ui_mod = @import("ui/ui.zig");
const platform = @import("platform/platform.zig");
const Headless = @import("platform/Headless.zig");
const window_mod = @import("platform/window.zig");
const view = @import("render/view.zig");
const DebugDraw = @import("render/DebugDraw.zig");
const Gpu = @import("render/Gpu.zig");
const Layer = @import("render/Layer.zig");
const NullRenderer = @import("render/Null.zig");
const renderer_seam = @import("render/renderer.zig");
const Scene = @import("render/Scene.zig");
const World = @import("World.zig");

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

/// Cameras one frame may submit. `cameras` returning more has the excess
/// dropped, since the views are a stack array.
pub const max_views: usize = 4;

/// Window height one step of `Ui.theme.scale` covers, in pixels.
pub const ui_scale_reference_height: u32 = 540;

/// Largest `Ui.theme.scale` derived from the window height. Above this the
/// overlay is bigger than the numbers on it are worth.
pub const max_ui_scale: u32 = 6;

/// Overlay pixel scale for a window `height` pixels tall.
///
/// One step per `ui_scale_reference_height`, rounded to nearest, clamped to
/// `[1, max_ui_scale]`, so the panel keeps its apparent size as the window
/// grows. `Config.ui_scale` overrides it, and the overlay lowers whichever it
/// is given until its content fits.

// -- backends ----------------------------------------------------------------

/// One platform type and one renderer type, chosen at compile time. `run`
/// takes one of the two declared here, or one a caller assembles itself.
pub const Backend = struct {
    Platform: type,
    Renderer: type,

    /// No window, no driver, and a run that ends after
    /// `Headless.default_frames` frames. Available on every target.
    pub const headless: Backend = .{ .Platform = Headless, .Renderer = NullRenderer };

    /// The platform's own window and the Vulkan renderer, where the target has
    /// them. Falls back to `headless` where it does not, so `run(.native, ...)`
    /// compiles everywhere.
    pub const native: Backend = if (builtin.os.tag == .windows)
        .{ .Platform = window_mod.Window, .Renderer = Gpu }
    else
        headless;
};

// -- configuration -----------------------------------------------------------

/// What the runtime opens and how it presents. Every field is a property of the
/// window or the device; a camera is the game's data and is asked for per frame
/// instead.
pub const Config = struct {
    title: [:0]const u8 = "voxel",
    window_w: u32 = 1280,
    window_h: u32 = 720,
    /// Client resolution is divided by this to get the render target. The
    /// overlay cycles it from 1 to 4.
    render_scale: u32 = 2,
    /// Overlay pixel scale, as an upper bound: the overlay lowers it when the
    /// panel would not fit the window. 0 derives one from the window height.
    ui_scale: u32 = 0,
    /// Wait for vertical blank when presenting. Off measures the renderer
    /// rather than the display.
    vsync: bool = true,
};

/// One frame's input, handed to the game so it never touches the platform.
pub const Frame = struct {
    /// Real seconds since the previous frame, already clamped to
    /// `max_frame_time`. Scale anything per-frame by this, never by a constant.
    dt: f32,
    /// Keys held and pointer state when this frame was polled. See
    /// `platform.Input`.
    input: platform.Input,
    /// True while the pointer is over an overlay widget. Ignore look and click
    /// input when set, or dragging a checkbox also swings the camera.
    ui_owns_mouse: bool,
    /// Whether the simulation is paused. The game still gets input, so the
    /// camera can be flown around a frozen scene.
    paused: bool,
};

/// Open a platform and a renderer and run until the platform says to stop.
///
/// Errors: whatever the renderer's `open`, `World.step` or the game's hooks
/// return. A renderer failure is described on the way out.
pub fn run(
    comptime backend: Backend,
    comptime Game: type,
    game: *Game,
    gpa: std.mem.Allocator,
    io: std.Io,
    cfg: Config,
) !void {
    const Renderer = backend.Renderer;
    comptime renderer_seam.assertSatisfiesSeam(Renderer);

    var world = try World.init(gpa);
    defer world.deinit();
    try world.useThreads(io, World.workerCount(0));
    try game.setup(&world);

    var win = try backend.Platform.open(.{
        .title = cfg.title,
        .width = cfg.window_w,
        .height = cfg.window_h,
    });
    defer win.close();

    var renderer = Renderer.open(gpa, rendererOptions(Renderer, &win, cfg)) catch |err| {
        return reportRendererError(Renderer, err);
    };
    defer renderer.close();

    var scene = try Scene.init(gpa);
    defer scene.deinit();

    var layer = Layer.init(gpa);
    defer layer.deinit();

    var debug = try DebugDraw.init(gpa);
    defer debug.deinit();

    var render_scale: u32 = cfg.render_scale;
    var settings: view.Settings = .default;

    var ui: ui_mod.Ui = .{};
    var overlay: overlay_mod.State = .{};
    var overlay_edge = false;
    var prev_mouse_down = false;

    log("renderer      {s}", .{renderer.deviceName()});

    var paused = false;
    var pause_edge = false;
    var frame: u64 = 0;
    var title_timer: u32 = 0;

    var accumulator: f32 = 0;
    var prev_time = std.Io.Timestamp.now(io, .awake).nanoseconds;

    profile.beginRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
    var window_frames: u32 = 0;

    while (win.pump()) {
        const frame_start = std.Io.Timestamp.now(io, .awake).nanoseconds;
        const frame_zone = profile.begin(.frame);

        const real_dt = @min(
            @as(f32, @floatFromInt(frame_start - prev_time)) / 1e9,
            max_frame_time,
        );
        prev_time = frame_start;

        const client = win.surfaceSize() orelse platform.Size{
            .w = cfg.window_w,
            .h = cfg.window_h,
        };
        const render_w = @max(160, client.w / render_scale);
        const render_h = @max(90, client.h / render_scale);

        const in = win.poll(client.w, client.h);
        if (in.isDown(.escape)) break;

        const mouse_down = in.isDown(.lmb);
        const ui_input: ui_mod.Input = .{
            .x = if (in.mouse) |m| m.x else -1,
            .y = if (in.mouse) |m| m.y else -1,
            .down = mouse_down,
            .prev_down = prev_mouse_down,
        };
        prev_mouse_down = mouse_down;

        if (in.isDown(.f1)) {
            if (!overlay_edge) overlay.visible = !overlay.visible;
            overlay_edge = true;
        } else overlay_edge = false;

        if (in.isDown(.p)) {
            if (!pause_edge) paused = !paused;
            pause_edge = true;
        } else pause_edge = false;

        const ui_owns_mouse = overlay.visible and ui.hot != 0;

        try game.input(&world, .{
            .dt = real_dt,
            .input = in,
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

        var views: [max_views]view.View = undefined;
        const submitted = collectViews(Game, game, &views, settings, render_w, render_h);

        debug.clear();
        game.drawDebug(&world, &debug);

        try layer.resize(client.w, client.h);
        layer.clear();
        var target = layer.canvasFor();
        game.drawUi(&target);
        if (overlay.visible) {
            ui.theme.scale = @intCast(if (cfg.ui_scale > 0) cfg.ui_scale else uiScaleFor(client.h));
            ui.beginFrame(target, ui_input);
            overlay_mod.draw(&ui, &overlay, &settings, &world, paused, .{
                .render_w = render_w,
                .render_h = render_h,
                .client_w = client.w,
                .client_h = client.h,
                .scale = &render_scale,
                .device = renderer.deviceName(),
            });
            ui.endFrame();
        }
        debug.render(&target, .{
            .camera = submitted[submitted.len - 1].camera,
            .settings = settings,
            .width = client.w,
            .height = client.h,
        });

        _ = renderer.draw(&scene, submitted, &layer) catch |err| {
            return reportRendererError(Renderer, err);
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

pub fn uiScaleFor(height: u32) u32 {
    const steps = (height + ui_scale_reference_height / 2) / ui_scale_reference_height;
    return std.math.clamp(steps, 1, max_ui_scale);
}

/// Turn a renderer failure into a message that says what to do about it.
pub fn reportRendererError(comptime Renderer: type, err: anyerror) anyerror {
    var buf: [256]u8 = undefined;
    log("renderer: {s}", .{Renderer.describeError(err, &buf)});
    if (err == error.VulkanLoaderMissing) {
        log("  no Vulkan loader found. Install your GPU vendor's driver.", .{});
    }
    return err;
}

/// Pair each of the game's cameras with the engine's settings and render
/// resolution, into `out`.
///
/// Returns the filled prefix of `out`, at most `max_views` long and never
/// empty: a game returning no camera gets a default one, since every renderer
/// asserts on an empty submission.
fn collectViews(
    comptime Game: type,
    game: *Game,
    out: *[max_views]view.View,
    settings: view.Settings,
    render_w: u32,
    render_h: u32,
) []const view.View {
    const cameras = game.cameras();
    if (cameras.len == 0) {
        out[0] = .{ .camera = .{}, .settings = settings, .width = render_w, .height = render_h };
        return out[0..1];
    }
    const count = @min(cameras.len, max_views);
    for (cameras[0..count], out[0..count]) |cam, *v| {
        v.* = .{ .camera = cam, .settings = settings, .width = render_w, .height = render_h };
    }
    return out[0..count];
}

/// The renderer options for `cfg`, with a surface when the platform has a
/// window to present into.
fn rendererOptions(comptime Renderer: type, win: anytype, cfg: Config) Renderer.Options {
    const handles = win.handles() orelse return .{ .vsync = cfg.vsync };
    return .{
        .surface = .{ .hinstance = handles.hinstance, .hwnd = handles.hwnd },
        .vsync = cfg.vsync,
    };
}

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// A game that counts its hooks and submits one of every debug primitive, so a
/// headless run can assert the whole frame ran and not merely that it returned.
const CountingGame = struct {
    setups: u32 = 0,
    inputs: u32 = 0,
    updates: u32 = 0,
    post_steps: u32 = 0,
    ui_draws: u32 = 0,
    debug_lines: usize = 0,
    /// Two cameras, so a run exercises submitting more than one.
    eyes: [2]view.Camera = .{
        .{ .pos = .init(0, 2, 6) },
        .{ .pos = .init(6, 2, 0), .yaw = 1.57 },
    },

    pub fn setup(self: *CountingGame, world: *World) !void {
        _ = world;
        self.setups += 1;
    }

    pub fn input(self: *CountingGame, world: *World, frame: Frame) !void {
        _ = world;
        _ = frame;
        self.inputs += 1;
    }

    pub fn cameras(self: *CountingGame) []const view.Camera {
        return &self.eyes;
    }

    pub fn update(self: *CountingGame, world: *World, dt: f32) !void {
        _ = world;
        _ = dt;
        self.updates += 1;
    }

    pub fn postStep(self: *CountingGame, world: *World) !void {
        _ = world;
        self.post_steps += 1;
    }

    pub fn drawDebug(self: *CountingGame, world: *World, debug: *DebugDraw) void {
        _ = world;
        debug.aabb(.init(0, 0, 0), .init(1, 1, 1), 0xff0000);
        debug.sphere(.init(2, 0, 0), 0.5, 0x00ff00);
        debug.arrow(.init(0, 0, 0), .init(0, 0, -3), 0x0000ff);
        debug.line(.init(-1, 0, 0), .init(1, 0, 0), 0xffffff);
        self.debug_lines = debug.count;
    }

    pub fn drawUi(self: *CountingGame, target: *canvas_mod.Canvas) void {
        target.fill(.init(0, 0, 4, 4), 0xffffff);
        self.ui_draws += 1;
    }
};

test "the frame loop runs headless, with no window and no Vulkan driver" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();

    var game: CountingGame = .{};
    try run(.headless, CountingGame, &game, gpa, threaded.io(), .{
        .title = "headless",
        .window_w = 160,
        .window_h = 90,
    });

    try testing.expectEqual(@as(u32, 1), game.setups);
    try testing.expectEqual(Headless.default_frames - 1, game.inputs);
    try testing.expect(game.ui_draws == game.inputs);
}

test "a headless run steps the world and draws every submitted view" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();

    var game: CountingGame = .{};
    try run(.headless, CountingGame, &game, gpa, threaded.io(), .{});

    try testing.expectEqual(game.updates, game.post_steps);
    try testing.expectEqual(@as(usize, if (DebugDraw.enabled) 12 + 24 * 3 + 5 + 1 else 0), game.debug_lines);
}

test "a game with no camera is still given one to render from" {
    const NoCameras = struct {
        pub fn cameras(_: *@This()) []const view.Camera {
            return &.{};
        }
    };
    var game: NoCameras = .{};
    var views: [max_views]view.View = undefined;
    const submitted = collectViews(NoCameras, &game, &views, .default, 320, 180);
    try testing.expectEqual(@as(usize, 1), submitted.len);
    try testing.expectEqual(@as(u32, 320), submitted[0].width);
}

test "a game submitting more cameras than the loop can carry has the excess dropped" {
    const ManyCameras = struct {
        eyes: [max_views + 3]view.Camera = @splat(.{}),
        pub fn cameras(self: *@This()) []const view.Camera {
            return &self.eyes;
        }
    };
    var game: ManyCameras = .{};
    var views: [max_views]view.View = undefined;
    const submitted = collectViews(ManyCameras, &game, &views, .default, 320, 180);
    try testing.expectEqual(max_views, submitted.len);
}
