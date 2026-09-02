//! The frame loop: open a platform and a renderer, run until told to stop.
//!
//! `run` owns the world, the platform, the renderer, the fixed timestep, the
//! profiling window and the debug overlay, and calls a game type for the rest.
//!
//! # Frame order
//!
//!   1. input        the game reads keys and edits the world
//!   2. simulate     zero or more times: `update`, `World.step`, `postStep`
//!   3. scene        pack the world for the device
//!   4. ui           `drawUi`, then the overlay
//!   5. draw         raymarch every submitted view and composite the last
//!
//! A paused frame runs no step, so neither `update` nor `postStep` runs on one,
//! and the accumulator is dropped rather than owed.
//!
//! The pointer is held for mouse look while `Config.pointer_lock` is set and the
//! window has focus, F1 has not released the mouse to the debug UI and the
//! simulation is running; the game is told which through
//! `Frame.pointer_locked`. It is asserted after `input`, so the flag describes
//! the state this frame's delta was measured under and a transition never reads
//! as a swing of the camera.
//!
//! The scene is drawn `Accumulator.remainder` seconds ahead of the last step,
//! via `Scene.render_lag`, so a frame that ran no step still shows motion.
//!
//! Allocation: `World.init`, `Scene` and `Layer` allocate; the loop body does
//! not, except through the game's own hooks.
//!
//! Thread safety: none.
const std = @import("std");

const engine = @import("engine");
const config = engine.config;
const profile = engine.profile;
const canvas_mod = engine.canvas;
const overlay_mod = engine.overlay;
const bodies_debug = engine.bodies;
const ui_mod = engine.ui;
const platform = engine.platform;
const view = engine.view;
const Layer = engine.Layer;
const renderer_seam = engine.renderer;
const Scene = engine.Scene;
const World = engine.World;

const Backend = @import("backend.zig").Backend;
const Config = @import("config.zig").Config;
const Frame = @import("frame.zig").Frame;
const render_list = @import("render_list.zig");
const timestep = @import("timestep.zig");
const ui_scale = @import("ui_scale.zig");

/// Frames between window-title refreshes.
const title_interval: u32 = 15;

/// Frames between profiling-window rolls.
const profile_interval: u32 = 20;

/// Smallest render target the loop will ask for, in pixels. A window scaled
/// past this renders at this instead of at nothing.
const min_render_w: u32 = 160;
const min_render_h: u32 = 90;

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
    return runWithWorld(backend, World, Game, game, gpa, io, cfg);
}

/// `run` with a `SceneWorld(Payload)` root instead of a bare simulation world.
pub fn runScene(
    comptime backend: Backend,
    comptime Payload: type,
    comptime Game: type,
    game: *Game,
    gpa: std.mem.Allocator,
    io: std.Io,
    cfg: Config,
) !void {
    return runWithWorld(backend, engine.SceneWorld(Payload), Game, game, gpa, io, cfg);
}

fn runWithWorld(
    comptime backend: Backend,
    comptime WorldType: type,
    comptime Game: type,
    game: *Game,
    gpa: std.mem.Allocator,
    io: std.Io,
    cfg: Config,
) !void {
    const Renderer = backend.Renderer;
    comptime renderer_seam.assertSatisfiesSeam(Renderer);

    var world = try WorldType.init(gpa);
    defer world.deinit();
    try world.useThreads(io, engine.World.workerCount(0));
    try game.setup(&world);

    const win = try backend.Platform.open(gpa, cfg.window);
    defer win.close();

    var renderer = Renderer.open(gpa, rendererOptions(Renderer, win, cfg)) catch |err| {
        return reportRendererError(Renderer, err);
    };
    defer renderer.close();

    var scene = try Scene.init(gpa);
    defer scene.deinit();

    var layer = Layer.init(gpa);
    defer layer.deinit();

    var render_scale: u32 = cfg.render_scale;
    var settings: view.Settings = .default;

    var ui: ui_mod.Ui = .{};
    var overlay: overlay_mod.State = .{};
    var debug_mouse_released = true;
    var debug_mouse_edge = false;
    var prev_mouse_down = false;

    log("renderer      {s}", .{renderer.deviceName()});

    var paused = false;
    var pause_edge = false;
    var frame: u64 = 0;
    var title_timer: u32 = 0;

    var accumulator: timestep.Accumulator = .{};
    var prev_time = std.Io.Timestamp.now(io, .awake).nanoseconds;

    profile.beginRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
    var window_frames: u32 = 0;

    var focused = true;
    var pointer_locked = false;
    defer win.setPointerLock(false);

    var running = true;
    while (running) {
        for (win.pollEvents()) |event| switch (event) {
            .close_requested => running = false,
            .focus_gained => focused = true,
            .focus_lost => focused = false,
            else => {},
        };
        if (!running) break;

        const frame_start = std.Io.Timestamp.now(io, .awake).nanoseconds;
        const frame_zone = profile.begin(.frame);

        const real_dt = timestep.Accumulator.clampFrameTime(
            @as(f32, @floatFromInt(frame_start - prev_time)) / 1e9,
        );
        prev_time = frame_start;

        const client = win.surfaceSize() orelse platform.Size{
            .w = cfg.window.width,
            .h = cfg.window.height,
        };
        const render_w = @max(min_render_w, client.w / render_scale);
        const render_h = @max(min_render_h, client.h / render_scale);

        const in = win.poll(client.w, client.h);
        if (in.isDown(.escape)) break;

        debug_mouse_released = debugMouse(debug_mouse_released, &debug_mouse_edge, in);
        const ui_input = debugUiInput(in, debug_mouse_released, &prev_mouse_down);

        if (in.isDown(.p)) {
            if (!pause_edge) paused = !paused;
            pause_edge = true;
        } else pause_edge = false;

        const ui_owns_mouse = debug_mouse_released and ui.hot != 0;
        const hold_pointer = shouldHoldPointer(cfg, focused, paused, debug_mouse_released);

        try game.input(&world, Frame{
            .dt = real_dt,
            .input = in,
            .ui_owns_mouse = ui_owns_mouse,
            .paused = paused,
            .pointer_locked = pointer_locked and hold_pointer,
        });

        win.setPointerLock(hold_pointer);
        pointer_locked = hold_pointer;

        if (paused) {
            accumulator.reset();
        } else {
            const steps = accumulator.spend(real_dt);
            for (0..steps) |_| {
                try game.update(&world, config.dt);
                _ = try world.step();
                try game.postStep(&world);
                frame += 1;
            }
        }

        scene.render_lag = accumulator.remainder;
        const sim = world.simWorld();
        _ = try scene.update(sim);

        var views: render_list.Views = undefined;
        const submitted = render_list.collect(Game, game, &views, settings, render_w, render_h);

        try layer.resize(client.w, client.h);
        layer.clear();
        var target = layer.canvasFor();
        game.drawUi(&target);
        if (submitted.len > 0) {
            _ = bodies_debug.draw(&target, submitted[0].camera, sim, overlay.bodies);
        }
        ui.theme.scale = @intCast(if (cfg.ui_scale > 0) cfg.ui_scale else ui_scale.forHeight(client.h));
        overlay.mouse_released = debug_mouse_released;
        ui.beginFrame(target, ui_input);
        overlay_mod.draw(&ui, &overlay, &settings, sim, paused, .{
            .render_w = render_w,
            .render_h = render_h,
            .client_w = client.w,
            .client_h = client.h,
            .scale = &render_scale,
            .device = renderer.deviceName(),
        });
        ui.endFrame();

        _ = renderer.draw(&scene, submitted, &layer) catch |err| {
            return reportRendererError(Renderer, err);
        };

        frame_zone.end();

        const now = std.Io.Timestamp.now(io, .awake).nanoseconds;
        overlay.pushFrameTime(@as(f32, @floatFromInt(now - frame_start)) / 1e6);

        window_frames += 1;
        if (window_frames >= profile_interval) {
            window_frames = 0;
            profile.roll(now);
        }

        title_timer += 1;
        if (title_timer >= title_interval) {
            title_timer = 0;
            setTitle(win, cfg, sim.last, frame, paused);
        }
    }
    profile.endRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
}

/// Replace the window title with the frame's headline counters.
fn setTitle(win: anytype, cfg: Config, stats: engine.core.Stats, frame: u64, paused: bool) void {
    var buf: [256]u8 = undefined;
    const title: [:0]const u8 = std.fmt.bufPrintZ(
        &buf,
        "{s} | frame {d} | bodies {d} ({d} dynamic, {d} awake) | contacts {d}{s}",
        .{
            cfg.window.title,
            frame,
            stats.bodies,
            stats.dynamic,
            stats.awake,
            stats.contacts,
            if (paused) " | PAUSED" else "",
        },
    ) catch cfg.window.title;
    win.setTitle(title.ptr);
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

/// The renderer options for `cfg`, with a surface when the platform has a
/// window to present into.
fn rendererOptions(comptime Renderer: type, win: anytype, cfg: Config) Renderer.Options {
    const native = win.handle() orelse return .{ .vsync = cfg.vsync };
    return switch (native) {
        .win32 => |w| .{
            .surface = .{ .hinstance = w.hinstance, .hwnd = w.hwnd },
            .vsync = cfg.vsync,
        },
    };
}

/// Toggle whether the debug UI has the mouse, on the press edge of F1.
fn debugMouse(released: bool, edge: *bool, input: platform.Input) bool {
    if (input.isDown(.f1)) {
        if (edge.*) return released;
        edge.* = true;
        return !released;
    }
    edge.* = false;
    return released;
}

/// Input for the debug UI, with mouse-look clicks filtered out.
fn debugUiInput(input: platform.Input, mouse_released: bool, prev_mouse_down: *bool) ui_mod.Input {
    const mouse = if (mouse_released) input.mouse else null;
    const mouse_down = mouse_released and input.isDown(.lmb);
    const out: ui_mod.Input = .{
        .x = if (mouse) |m| m.x else -1,
        .y = if (mouse) |m| m.y else -1,
        .down = mouse_down,
        .prev_down = if (mouse_released) prev_mouse_down.* else false,
    };
    prev_mouse_down.* = mouse_down;
    return out;
}

/// Whether the platform should hold the pointer for mouse-look.
fn shouldHoldPointer(cfg: Config, focused: bool, paused: bool, debug_mouse_released: bool) bool {
    return cfg.pointer_lock and focused and !paused and !debug_mouse_released;
}

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// A game that counts its hooks, so a headless run can assert the whole frame
/// ran.
const CountingGame = struct {
    setups: u32 = 0,
    inputs: u32 = 0,
    updates: u32 = 0,
    post_steps: u32 = 0,
    ui_draws: u32 = 0,
    /// Two cameras, so a run submits more than one.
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

    pub fn drawUi(self: *CountingGame, target: *canvas_mod.Canvas) void {
        target.fill(.init(0, 0, 4, 4), 0xffffff);
        self.ui_draws += 1;
    }
};

const CountingSceneGame = struct {
    setups: u32 = 0,
    inputs: u32 = 0,
    updates: u32 = 0,
    post_steps: u32 = 0,
    ui_draws: u32 = 0,
    eyes: [1]view.Camera = .{.{ .pos = .init(0, 2, 6) }},

    const SceneWorld = engine.SceneWorld(void);

    pub fn setup(self: *CountingSceneGame, world: *SceneWorld) !void {
        _ = world;
        self.setups += 1;
    }

    pub fn input(self: *CountingSceneGame, world: *SceneWorld, frame: Frame) !void {
        _ = world;
        _ = frame;
        self.inputs += 1;
    }

    pub fn cameras(self: *CountingSceneGame) []const view.Camera {
        return &self.eyes;
    }

    pub fn update(self: *CountingSceneGame, world: *SceneWorld, dt: f32) !void {
        _ = world;
        _ = dt;
        self.updates += 1;
    }

    pub fn postStep(self: *CountingSceneGame, world: *SceneWorld) !void {
        _ = world;
        self.post_steps += 1;
    }

    pub fn drawUi(self: *CountingSceneGame, target: *canvas_mod.Canvas) void {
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
        .window = .{ .title = "headless", .width = 160, .height = 90 },
    });

    try testing.expectEqual(@as(u32, 1), game.setups);
    try testing.expectEqual(engine.Headless.default_frames - 1, game.inputs);
    try testing.expect(game.ui_draws == game.inputs);
}

test "a headless run pairs every update hook with a post-step hook" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();

    var game: CountingGame = .{};
    try run(.headless, CountingGame, &game, gpa, threaded.io(), .{});

    try testing.expectEqual(game.updates, game.post_steps);
}

test "a headless scene run uses the authored world root" {
    const gpa = testing.allocator;
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();

    var game: CountingSceneGame = .{};
    try runScene(.headless, void, CountingSceneGame, &game, gpa, threaded.io(), .{});

    try testing.expectEqual(@as(u32, 1), game.setups);
    try testing.expect(game.inputs > 0);
    try testing.expectEqual(game.updates, game.post_steps);
}

test "F1 toggles the debug mouse on press edges only" {
    var edge = false;
    var input: platform.Input = .{};

    input.keys.insert(.f1);
    try testing.expect(!debugMouse(true, &edge, input));
    try testing.expect(!debugMouse(false, &edge, input));

    input.keys.remove(.f1);
    try testing.expect(!debugMouse(false, &edge, input));

    input.keys.insert(.f1);
    try testing.expect(debugMouse(false, &edge, input));
}

test "mouse-look clicks do not reach the debug UI" {
    var input: platform.Input = .{ .mouse = .{ .x = 40, .y = 20 } };
    input.keys.insert(.lmb);

    var prev_mouse_down = true;
    const out = debugUiInput(input, false, &prev_mouse_down);

    try testing.expectEqual(@as(i32, -1), out.x);
    try testing.expectEqual(@as(i32, -1), out.y);
    try testing.expect(!out.down);
    try testing.expect(!out.prev_down);
    try testing.expect(!prev_mouse_down);
}

test "debug mouse release controls pointer lock without hiding the overlay" {
    const cfg: Config = .{ .pointer_lock = true };
    try testing.expect(shouldHoldPointer(cfg, true, false, false));
    try testing.expect(!shouldHoldPointer(cfg, true, false, true));
    try testing.expect(!shouldHoldPointer(cfg, true, true, false));
    try testing.expect(!shouldHoldPointer(cfg, false, false, false));
}
