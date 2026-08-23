//! Demo driver for the engine.
//!
//! Four modes, selected by argument:
//!
//!   (default)      open a window and run interactively (Windows only)
//!   --headless     scripted run printing frame statistics
//!   --screenshot P render one frame to a PNG at P and exit
//!   --bench N      time N frames and print a summary
//!
//! On a non-Windows target the interactive mode is unavailable and the headless
//! path runs instead.
//!
//! Arguments:
//!
//!   --frames N       frames to simulate in headless mode (default 300)
//!   --width N        render width; height follows at 16:9
//!   --native         interactive: render at full window resolution
//!   --no-vsync       interactive: present as fast as the device will
//!   --ui-scale N     overlay pixel scale; 0 derives one from window height
//!   --obj            headless: also write OBJ snapshots to out/
//!   --overlay        screenshot: draw the debug overlay into the image
//!   --shoot          screenshot and bench: sever a wall before rendering
//!   --warmup N       screenshot and bench: simulate N frames first
//!   --cam x,y,z,yaw,pitch   screenshot camera
//!
//! The scene is one room: a floor and four walls of concrete, anchored to the
//! floor, built by `buildRoom`.
const std = @import("std");
const builtin = @import("builtin");
const v = @import("voxel");

const Vec3 = v.math.Vec3;
const IVec3 = v.math.IVec3;

/// Room dimensions in voxels. At 0.1 m per voxel this is a 6 x 3 x 6 m room.
const room_w = 60;
const room_h = 30;
const room_d = 60;
const wall = 2;

/// Height at which the scripted demo severs the front wall.
const cut_y = 22;

// -- fixed timestep ----------------------------------------------------------
//
// The solver is only stable at `config.dt`, so the frame rate must decide how
// MANY steps run, never how big they are. Real elapsed time goes into an
// accumulator that is spent one whole `config.dt` at a time; the sub-step
// remainder stays put for the next frame, which is what keeps the long-run
// average at exactly 1/dt steps per second whatever the fps.
//
// This is Bullet's `stepSimulation(dt, maxSubSteps, fixedTimeStep)` and Unity's
// FixedUpdate backlog. Both cap the catch-up and let the surplus time drop, so
// a machine that cannot simulate in real time runs in slow motion instead of
// owing an ever-growing debt.

/// Longest real interval one frame may contribute. A hitch -- a resize, a
/// breakpoint, a stalled swapchain -- is truncated here rather than turning
/// into a burst of steps. Gaffer's "Fix Your Timestep!" uses the same 0.25 s.
const max_frame_time: f32 = 0.25;

/// Fixed steps a single frame may run, Bullet's `maxSubSteps`. `world.step` is
/// expensive (collapse, contacts, solve), so this is deliberately small: enough
/// to absorb a brief hitch, low enough that a slow frame cannot multiply its
/// own cost and spiral.
const max_steps_per_frame: u32 = 4;

/// Seconds between shots while fire is held. Was a frame count, which made the
/// fire rate scale with fps too.
const shoot_interval: f32 = 0.1;

const Options = struct {
    headless: bool = false,
    frames: usize = 300,
    /// Internal render resolution. Raymarching is one GPU thread per pixel, so
    /// this is the main performance dial.
    res_w: u32 = 480,
    res_h: u32 = 270,
    write_obj: bool = false,
    /// Render a single frame to a PNG and exit. Useful for checking the
    /// renderer without a display, and for CI.
    screenshot: ?[]const u8 = null,
    /// Frames to simulate before taking the screenshot.
    warmup: usize = 0,
    /// Sever the wall before rendering the screenshot.
    shoot: bool = false,
    /// Interactive render scale: client resolution is divided by this.
    render_scale: u32 = 2,
    /// Overlay pixel scale. 0 picks one from the window height, so the panel is
    /// readable on a high-DPI display without being enormous on a small one.
    ui_scale: u32 = 0,
    /// Draw the debug overlay into the screenshot, for checking it without a
    /// display.
    overlay: bool = false,
    /// Wait for vertical blank when presenting. Off measures the renderer
    /// rather than the display.
    vsync: bool = true,
    /// Screenshot camera: x,y,z,yaw,pitch. Defaults to a three-quarter view.
    cam: v.view.Camera = .{
        .pos = Vec3.init(10.0, 6.0, 12.0),
        .yaw = -0.665,
        .pitch = -0.415,
    },
};

pub fn main(init: std.process.Init.Minimal) !void {
    var debug_allocator: std.heap.DebugAllocator(.{}) = .init;
    defer _ = debug_allocator.deinit();
    const gpa = debug_allocator.allocator();

    // Concurrency and file I/O both come through `std.Io` in 0.16.
    var threaded: std.Io.Threaded = .init(gpa, .{
        .environ = init.environ,
        .argv0 = .init(init.args),
    });
    defer threaded.deinit();
    const io = threaded.io();

    const opts = try parseArgs(gpa, init.args);

    if (opts.screenshot) |path| return runScreenshot(gpa, io, opts, path);
    if (opts.headless or builtin.os.tag != .windows) {
        return runHeadless(gpa, io, opts);
    }
    return runInteractive(gpa, io, opts);
}

// -- screenshot --------------------------------------------------------------

fn runScreenshot(gpa: std.mem.Allocator, io: std.Io, opts: Options, path: []const u8) !void {
    var world = try v.World.init(gpa);
    defer world.deinit();
    const room = try buildRoom(&world);

    if (opts.shoot) {
        const s = try severFrontWall(&world, room);
        log("severed {d} voxels in {d} carves", .{ s.removed, s.shots });
    }
    for (0..opts.warmup) |_| _ = try world.step();

    var gpu = v.Gpu.open(gpa, .{ .surface = null }) catch |err| return reportGpuError(err);
    defer gpu.close();

    var scene = v.Scene.init(gpa);
    defer scene.deinit();

    var settings: v.view.Settings = .default;

    if (opts.overlay) {
        // Fill one measurement window so the overlay has real numbers to show,
        // then close it. Without this the panel would render "MEASURING...".
        v.profile.beginRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
        for (0..20) |_| {
            const z = v.profile.begin(.frame);
            _ = try world.step();
            _ = try scene.update(&world);
            _ = try gpu.draw(&scene, opts.cam, settings, opts.res_w, opts.res_h, null);
            z.end();
        }
        v.profile.roll(std.Io.Timestamp.now(io, .awake).nanoseconds);
    }

    _ = try scene.update(&world);
    _ = try gpu.draw(&scene, opts.cam, settings, opts.res_w, opts.res_h, null);

    const pixels = try gpa.alloc(u32, @as(usize, opts.res_w) * opts.res_h);
    defer gpa.free(pixels);
    try gpu.readScene(pixels);

    var shot_canvas = v.canvas.Canvas.init(pixels, opts.res_w, opts.res_h);
    drawCrosshair(&shot_canvas);

    if (opts.overlay) {
        var state: v.overlay.State = .{};
        // A synthetic frame-time trace, so the sparkline is not a flat line in
        // a still image.
        for (0..60) |i| {
            const t: f32 = @floatFromInt(i);
            state.pushFrameTime(6.0 + 3.0 * @sin(t * 0.35));
        }
        var ui: v.ui.Ui = .{};
        ui.theme.scale = @intCast(@max(1, opts.ui_scale));
        ui.beginFrame(v.canvas.Canvas.init(pixels, opts.res_w, opts.res_h), .{});
        v.overlay.draw(&ui, &state, &settings, &world, false, null);
        ui.endFrame();

        // Print the same window the overlay is showing, so the two can be
        // compared directly. If they ever disagree, one of them is lying.
        var text: std.ArrayList(u8) = .empty;
        defer text.deinit(gpa);
        try v.profile.reportOf(&v.profile.snapshot, gpa, &text);
        log("{s}", .{text.items});
    }

    try v.png.writeFile(gpa, io, path, pixels, opts.res_w, opts.res_h);
    log("wrote {s} ({d}x{d}) on {s}, bodies {d}, dynamic {d}", .{
        path,
        opts.res_w,
        opts.res_h,
        gpu.deviceName(),
        world.bodies.count(),
        world.dynamicCount(),
    });
}

/// Turn a renderer failure into a message that says what to do about it.
fn reportGpuError(err: anyerror) anyerror {
    var buf: [256]u8 = undefined;
    log("renderer: {s}", .{v.Gpu.describeError(err, &buf)});
    if (err == error.VulkanLoaderMissing) {
        log("  no Vulkan loader found. Install your GPU vendor's driver.", .{});
    }
    return err;
}

// -- interactive -------------------------------------------------------------

fn runInteractive(gpa: std.mem.Allocator, io: std.Io, opts: Options) !void {
    const Window = v.window.Window;
    const Key = v.window.Key;

    var world = try v.World.init(gpa);
    defer world.deinit();
    _ = try buildRoom(&world);

    var win = try Window.open("voxel-destruction", 1280, 720);
    defer win.close();

    const handles = win.handles();
    var gpu = v.Gpu.open(gpa, .{
        .surface = .{ .hinstance = handles.hinstance, .hwnd = handles.hwnd },
        .vsync = opts.vsync,
    }) catch |err| return reportGpuError(err);
    defer gpu.close();

    var scene = v.Scene.init(gpa);
    defer scene.deinit();

    var layer = v.Layer.init(gpa);
    defer layer.deinit();

    var render_scale: u32 = opts.render_scale;

    var cam: v.view.Camera = .{
        .pos = Vec3.init(3.0, 1.7, 11.0),
        .yaw = 0,
        .pitch = -0.05,
    };
    var settings: v.view.Settings = .default;

    var ui: v.ui.Ui = .{};
    var overlay: v.overlay.State = .{};
    // Overlay pixel scale: a fixed apparent size, so the panel does not grow
    // with the window. Auto-picked from window height for high-DPI displays.
    const ui_scale_override: u32 = opts.ui_scale;
    var overlay_edge = false;
    var prev_mouse_down = false;

    log("renderer      {s}", .{gpu.deviceName()});
    log("controls", .{});
    log("  WASD          move             mouse (hold left)  look", .{});
    log("  arrows        look             space / ctrl       up / down", .{});
    log("  shift         move faster      F or right-click   shoot", .{});
    log("  F1            toggle overlay   P                  pause", .{});
    log("  Esc           quit", .{});

    var paused = false;
    var pause_edge = false;
    var shoot_cooldown: f32 = 0;
    var frame: u64 = 0;
    var title_timer: u32 = 0;

    // Unspent real time, always in `[0, config.dt)` after the step loop.
    var accumulator: f32 = 0;
    var prev_time = std.Io.Timestamp.now(io, .awake).nanoseconds;

    // The overlay displays a completed measurement window while the next one
    // fills, so the numbers on screen hold still long enough to read.
    v.profile.beginRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
    var window_frames: u32 = 0;

    while (win.pump()) {
        if (win.isDown(Key.escape)) break;
        const frame_start = std.Io.Timestamp.now(io, .awake).nanoseconds;
        const frame_zone = v.profile.begin(.frame);

        const real_dt = @min(
            @as(f32, @floatFromInt(frame_start - prev_time)) / 1e9,
            max_frame_time,
        );
        prev_time = frame_start;

        const client = win.clientSize() orelse Window.Size{ .w = opts.res_w, .h = opts.res_h };
        const render_w = @max(160, client.w / render_scale);
        const render_h = @max(90, client.h / render_scale);

        win.setPointerSpace(client.w, client.h);

        // -- overlay input ---------------------------------------------------
        const mouse = win.mousePos();
        const mouse_down = win.isDown(Key.lbutton);
        const ui_input: v.ui.Input = .{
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

        // While the pointer is over a widget the overlay owns it, so dragging a
        // checkbox does not also swing the camera.
        const ui_owns_mouse = overlay.visible and ui.hot != 0;

        // -- input -----------------------------------------------------------
        // Metres and radians per second, scaled by the real frame time: the old
        // per-frame constants made the camera fly at high fps too. The values
        // are the originals multiplied by 60, so the feel at 60 fps is unchanged.
        const units_per_sec: f32 = if (win.isDown(Key.shift)) 8.4 else 3.0;
        const speed: f32 = units_per_sec * real_dt;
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

        const look_speed: f32 = 1.8 * real_dt;
        var dyaw: f32 = 0;
        var dpitch: f32 = 0;
        if (win.isDown(Key.left)) dyaw -= look_speed;
        if (win.isDown(Key.right)) dyaw += look_speed;
        if (win.isDown(Key.up)) dpitch += look_speed;
        if (win.isDown(Key.down)) dpitch -= look_speed;

        const md = win.mouseDelta();
        if (mouse_down and !ui_owns_mouse) {
            dyaw += md.dx * 0.004;
            dpitch -= md.dy * 0.004;
        }
        if (dyaw != 0 or dpitch != 0) cam.look(dyaw, dpitch);

        if (win.isDown(Key.p)) {
            if (!pause_edge) paused = !paused;
            pause_edge = true;
        } else pause_edge = false;

        // -- shoot -----------------------------------------------------------
        if (shoot_cooldown > 0) shoot_cooldown = @max(0, shoot_cooldown - real_dt);
        if (shoot_cooldown == 0 and (win.isDown(Key.f) or win.isDown(Key.rbutton))) {
            if (gpu.pick) |p| {
                if (p.t <= 100.0) {
                    // Carve slightly past the impact point so the sphere bites
                    // into the surface instead of grazing it.
                    const b = cam.basis();
                    const center = p.point(cam).add(b.forward.scale(0.12));
                    if (world.carveSphere(center, 0.3) > 0) shoot_cooldown = shoot_interval;
                }
            }
        }

        // -- simulate and draw ----------------------------------------------
        if (paused) {
            // Time spent paused is not owed to the solver, and the pose on
            // screen is exact, so nothing is extrapolated either.
            accumulator = 0;
        } else {
            accumulator += real_dt;

            // Steps owed, and how many of them this frame will actually run.
            // The owed count leaves the accumulator either way -- capping the
            // work drops the surplus rather than carrying a debt forward, which
            // is what makes an overloaded frame slow the world down instead of
            // starting a spiral.
            const owed: u32 = @intFromFloat(accumulator / v.config.dt);
            accumulator -= @as(f32, @floatFromInt(owed)) * v.config.dt;
            const steps = @min(owed, max_steps_per_frame);
            for (0..steps) |_| {
                _ = try world.step();
                frame += 1;
            }
        }

        // Everything the shader reads is drawn one accumulator-remainder ahead
        // of the last step, so frames that ran no step still show motion.
        scene.render_lag = accumulator;
        _ = try scene.update(&world);

        try layer.resize(client.w, client.h);
        layer.clear();
        var target = layer.canvasFor();
        drawCrosshair(&target);
        if (overlay.visible) {
            ui.theme.scale = @intCast(if (ui_scale_override > 0)
                ui_scale_override
            else
                std.math.clamp(client.h / 700, 1, 3));
            ui.beginFrame(target, ui_input);
            v.overlay.draw(&ui, &overlay, &settings, &world, paused, .{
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

        // Close the profiling window a few times a second.
        window_frames += 1;
        if (window_frames >= 20) {
            window_frames = 0;
            v.profile.roll(now);
        }

        title_timer += 1;
        if (title_timer >= 15) {
            title_timer = 0;
            var buf: [256]u8 = undefined;
            const s = world.last;
            const title = std.fmt.bufPrintZ(
                &buf,
                "voxel-destruction | frame {d} | bodies {d} ({d} dynamic, {d} awake) | contacts {d}{s}",
                .{ frame, s.bodies, s.dynamic, s.awake, s.contacts, if (paused) " | PAUSED" else "" },
            ) catch "voxel-destruction";
            win.setTitle(title);
        }
    }
    v.profile.endRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
}

/// A small crosshair, so it is obvious where a shot will land. Drawn at native
/// resolution, so it stays one pixel thick whatever the render scale is.
fn drawCrosshair(target: *v.canvas.Canvas) void {
    const cx = @divTrunc(target.width, 2);
    const cy = @divTrunc(target.height, 2);
    const arm = 6;
    target.fill(.init(cx - arm, cy, arm * 2 + 1, 1), 0xffffff);
    target.fill(.init(cx, cy - arm, 1, arm * 2 + 1), 0xffffff);
    target.fill(.init(cx - 1, cy - 1, 3, 3), 0x000000);
    target.fill(.init(cx, cy, 1, 1), 0xffffff);
}

// -- headless ----------------------------------------------------------------

fn runHeadless(gpa: std.mem.Allocator, io: std.Io, opts: Options) !void {
    var world = try v.World.init(gpa);
    defer world.deinit();

    const room = try buildRoom(&world);

    log("scene", .{});
    {
        const body = world.get(room).?;
        log("  room          {d} voxels, {d} chunks, {d:.0} kg", .{
            body.grid.solid,
            body.grid.chunkCount(),
            body.mass,
        });
        log("  surface       {d} voxels of {d} ({d:.1}%)", .{
            body.surface.items.len,
            body.grid.solid,
            100.0 * @as(f32, @floatFromInt(body.surface.items.len)) /
                @as(f32, @floatFromInt(body.grid.solid)),
        });
    }

    try maybeExport(gpa, io, &world, opts, "00-intact.obj");

    // Shot one: a hole, which must NOT collapse anything. The wall is still
    // connected around it, so this is the case that catches an over-eager
    // labeller.
    log("", .{});
    log("shot 1: single sphere through the front wall", .{});
    {
        const body = world.get(room).?;
        const center = body.voxelCenterWorld(IVec3.init(room_w / 2, 12, wall / 2));
        const removed = world.carveSphere(center, 0.45);
        const stats = try world.step();
        log("  removed {d} voxels -> splits {d}, fragments {d}", .{
            removed, stats.splits, stats.fragments_created,
        });
    }

    // Shot two: sever the top of the front wall.
    log("", .{});
    log("shot 2: sweep that severs the top of the front wall", .{});
    const severed = try severFrontWall(&world, room);
    log("  {d} voxels removed by {d} spherical carves", .{ severed.removed, severed.shots });

    const collapse = try world.step();
    log("  splits {d}, fragments {d}, dust {d} voxels, dropped {d}", .{
        collapse.splits,
        collapse.fragments_created,
        collapse.dust_voxels,
        collapse.fragments_dropped,
    });

    var start_y: f32 = 0;
    var tracked: v.Body.Id = .none;
    {
        var it = world.bodies.iterator();
        var best: u64 = 0;
        while (it.next()) |e| {
            if (e.ptr.kind != .dynamic) continue;
            if (e.ptr.grid.solid > best) {
                best = e.ptr.grid.solid;
                tracked = e.id;
                start_y = e.ptr.pos.y;
            }
        }
    }
    try maybeExport(gpa, io, &world, opts, "01-severed.obj");

    log("", .{});
    log("simulating {d} frames", .{opts.frames});
    log("  {s:>5} {s:>7} {s:>7} {s:>6} {s:>6} {s:>9} {s:>7}", .{
        "frame", "bodies", "dynamic", "awake", "sleep", "contacts", "pen(mm)",
    });

    var worst_ns: i96 = 0;
    var total_ns: i96 = 0;
    for (0..opts.frames) |i| {
        const t0 = std.Io.Timestamp.now(io, .awake).nanoseconds;
        const stats = try world.step();
        const dt = std.Io.Timestamp.now(io, .awake).nanoseconds - t0;
        total_ns += dt;
        worst_ns = @max(worst_ns, dt);

        if (i % 30 == 0 or i + 1 == opts.frames) {
            log("  {d:>5} {d:>7} {d:>7} {d:>6} {d:>6} {d:>9} {d:>7.2}", .{
                stats.frame,
                stats.bodies,
                stats.dynamic,
                stats.awake,
                stats.asleep,
                stats.contacts,
                stats.max_penetration * 1000.0,
            });
        }
    }

    try maybeExport(gpa, io, &world, opts, "02-settled.obj");

    log("", .{});
    log("result", .{});
    log("  frame time    mean {d:.3} ms, worst {d:.3} ms", .{
        @as(f64, @floatFromInt(total_ns)) / @as(f64, @floatFromInt(@max(opts.frames, 1))) / 1e6,
        @as(f64, @floatFromInt(worst_ns)) / 1e6,
    });

    if (world.get(tracked)) |body| {
        const dropped = start_y - body.pos.y;
        log("  largest fragment {d} voxels, fell {d:.3} m, {s}", .{
            body.grid.solid,
            dropped,
            if (body.asleep) "at rest" else "still moving",
        });
        log("  {s}", .{if (dropped > 0.1)
            "PASS: the unsupported section came free and fell"
        else
            "FAIL: the fragment did not fall"});
    } else {
        log("  FAIL: severing the wall produced no fragment", .{});
    }
}

// -- scene -------------------------------------------------------------------

/// Floor plus four walls, anchored to the floor. No ceiling, so it is easy to
/// see into.
fn buildRoom(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    const concrete = v.material.concrete;

    // Anything in the floor slab counts as anchored: this is what holds the
    // building up, and whatever loses its path to it falls.
    body.anchor_below = wall - 1;

    const gpa = world.gpa;
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, 0, 0), IVec3.init(room_w - 1, wall - 1, room_d - 1), concrete);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, wall, 0), IVec3.init(wall - 1, room_h - 1, room_d - 1), concrete);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(room_w - wall, wall, 0), IVec3.init(room_w - 1, room_h - 1, room_d - 1), concrete);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(wall, wall, 0), IVec3.init(room_w - wall - 1, room_h - 1, wall - 1), concrete);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(wall, wall, room_d - wall), IVec3.init(room_w - wall - 1, room_h - 1, room_d - 1), concrete);

    try body.refresh(gpa);
    body.dirty = false;
    return id;
}

const Sweep = struct { removed: u32 = 0, shots: u32 = 0 };

/// Cut the top of the front wall free: a horizontal slot across it, then a
/// vertical cut at each end to separate it from the side walls. All sphere
/// carves, so the break edge is ragged rather than a clean plane.
fn severFrontWall(world: *v.World, room: v.Body.Id) !Sweep {
    var out: Sweep = .{};
    const radius = 0.22; // just over two voxels

    var x: i32 = wall;
    while (x <= room_w - wall - 1) : (x += 3) {
        const body = world.get(room) orelse break;
        const c = body.voxelCenterWorld(IVec3.init(x, cut_y, wall / 2));
        out.removed += world.carveSphere(c, radius);
        out.shots += 1;
    }

    for ([_]i32{ wall, room_w - wall - 1 }) |edge_x| {
        var y: i32 = cut_y;
        while (y <= room_h - 1) : (y += 3) {
            const body = world.get(room) orelse break;
            const c = body.voxelCenterWorld(IVec3.init(edge_x, y, wall / 2));
            out.removed += world.carveSphere(c, radius);
            out.shots += 1;
        }
    }
    return out;
}

// -- plumbing ----------------------------------------------------------------

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}

fn parseArgs(gpa: std.mem.Allocator, args: std.process.Args) !Options {
    var opts: Options = .{};
    // Windows argv is WTF-16, so decoding it needs an allocator.
    var it = try args.iterateAllocator(gpa);
    defer it.deinit();
    _ = it.next(); // argv[0]

    var pending: enum { none, frames, width, screenshot, warmup, cam, ui_scale } = .none;
    while (it.next()) |arg| {
        switch (pending) {
            .frames => {
                opts.frames = try std.fmt.parseInt(usize, arg, 10);
                pending = .none;
                continue;
            },
            .width => {
                opts.res_w = try std.fmt.parseInt(u32, arg, 10);
                opts.res_h = opts.res_w * 9 / 16;
                pending = .none;
                continue;
            },
            .screenshot => {
                opts.screenshot = try gpa.dupe(u8, arg);
                pending = .none;
                continue;
            },
            .warmup => {
                opts.warmup = try std.fmt.parseInt(usize, arg, 10);
                pending = .none;
                continue;
            },
            .ui_scale => {
                opts.ui_scale = try std.fmt.parseInt(u32, arg, 10);
                pending = .none;
                continue;
            },
            .cam => {
                // x,y,z,yaw,pitch
                var f = std.mem.splitScalar(u8, arg, ',');
                opts.cam.pos.x = try std.fmt.parseFloat(f32, f.next() orelse return error.BadCamera);
                opts.cam.pos.y = try std.fmt.parseFloat(f32, f.next() orelse return error.BadCamera);
                opts.cam.pos.z = try std.fmt.parseFloat(f32, f.next() orelse return error.BadCamera);
                opts.cam.yaw = try std.fmt.parseFloat(f32, f.next() orelse return error.BadCamera);
                opts.cam.pitch = try std.fmt.parseFloat(f32, f.next() orelse return error.BadCamera);
                pending = .none;
                continue;
            },
            .none => {},
        }
        if (std.mem.eql(u8, arg, "--headless")) {
            opts.headless = true;
        } else if (std.mem.eql(u8, arg, "--obj")) {
            opts.write_obj = true;
        } else if (std.mem.eql(u8, arg, "--frames")) {
            pending = .frames;
        } else if (std.mem.eql(u8, arg, "--width")) {
            pending = .width;
        } else if (std.mem.eql(u8, arg, "--screenshot")) {
            pending = .screenshot;
        } else if (std.mem.eql(u8, arg, "--warmup")) {
            pending = .warmup;
        } else if (std.mem.eql(u8, arg, "--shoot")) {
            opts.shoot = true;
        } else if (std.mem.eql(u8, arg, "--overlay")) {
            opts.overlay = true;
        } else if (std.mem.eql(u8, arg, "--native")) {
            opts.render_scale = 1;
        } else if (std.mem.eql(u8, arg, "--no-vsync")) {
            opts.vsync = false;
        } else if (std.mem.eql(u8, arg, "--ui-scale")) {
            pending = .ui_scale;
        } else if (std.mem.eql(u8, arg, "--cam")) {
            pending = .cam;
        }
    }
    return opts;
}

fn maybeExport(
    gpa: std.mem.Allocator,
    io: std.Io,
    world: *v.World,
    opts: Options,
    name: []const u8,
) !void {
    if (!opts.write_obj) return;
    std.Io.Dir.cwd().createDirPath(io, "out") catch {};

    var path_buf: [512]u8 = undefined;
    const path = try std.fmt.bufPrint(&path_buf, "out/{s}", .{name});

    const stats = try v.obj.writeWorldToFile(gpa, io, world, path);
    log("  wrote {s}: {d} bodies, {d} quads for {d} voxel faces ({d:.1}x merge)", .{
        path, stats.bodies, stats.quads, stats.faces, stats.mergeRatio(),
    });
}
