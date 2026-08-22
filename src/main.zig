//! voxel-destruction: interactive demo.
//!
//! Default run opens a window: one room, raymarched voxels, and you can shoot
//! holes in it and watch the unsupported parts fall.
//!
//! `--headless` runs the scripted version instead -- build the room, sever a
//! wall, simulate, print the numbers. That is the one that works over a
//! terminal and in CI.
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

const Options = struct {
    headless: bool = false,
    frames: usize = 300,
    /// Internal render resolution. Raymarching is per-pixel on the CPU, so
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
    /// Screenshot camera: x,y,z,yaw,pitch. Defaults to a three-quarter view.
    cam: v.raymarch.Camera = .{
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
    return runInteractive(gpa, opts);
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

    var fb = try v.raymarch.Framebuffer.init(gpa, opts.res_w, opts.res_h);
    defer fb.deinit(gpa);

    v.raymarch.render(&world, opts.cam, fb);
    drawCrosshair(fb);

    try v.png.writeFile(gpa, io, path, fb.pixels, fb.width, fb.height);
    log("wrote {s} ({d}x{d}), bodies {d}, dynamic {d}", .{
        path, fb.width, fb.height, world.bodies.count(), world.dynamicCount(),
    });
}

// -- interactive -------------------------------------------------------------

fn runInteractive(gpa: std.mem.Allocator, opts: Options) !void {
    const Window = v.window.Window;
    const Key = v.window.Key;

    var world = try v.World.init(gpa);
    defer world.deinit();
    _ = try buildRoom(&world);

    var fb = try v.raymarch.Framebuffer.init(gpa, opts.res_w, opts.res_h);
    defer fb.deinit(gpa);

    var win = try Window.open("voxel-destruction", 1280, 720, opts.res_w, opts.res_h);
    defer win.close();

    var cam: v.raymarch.Camera = .{
        .pos = Vec3.init(3.0, 1.7, 11.0),
        .yaw = 0,
        .pitch = -0.05,
    };

    log("controls", .{});
    log("  WASD          move             mouse (hold left)  look", .{});
    log("  arrows        look             space / ctrl       up / down", .{});
    log("  shift         move faster      F or right-click   shoot", .{});
    log("  P             pause            Esc                quit", .{});

    var paused = false;
    var pause_edge = false;
    var shoot_cooldown: u32 = 0;
    var frame: u64 = 0;
    var title_timer: u32 = 0;

    while (win.pump()) {
        if (win.isDown(Key.escape)) break;

        // -- input -----------------------------------------------------------
        const speed: f32 = if (win.isDown(Key.shift)) 0.14 else 0.05;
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

        const look_speed: f32 = 0.03;
        var dyaw: f32 = 0;
        var dpitch: f32 = 0;
        if (win.isDown(Key.left)) dyaw -= look_speed;
        if (win.isDown(Key.right)) dyaw += look_speed;
        if (win.isDown(Key.up)) dpitch += look_speed;
        if (win.isDown(Key.down)) dpitch -= look_speed;

        const md = win.mouseDelta();
        if (win.isDown(Key.lbutton)) {
            dyaw += md.dx * 0.004;
            dpitch -= md.dy * 0.004;
        }
        if (dyaw != 0 or dpitch != 0) cam.look(dyaw, dpitch);

        if (win.isDown(Key.p)) {
            if (!pause_edge) paused = !paused;
            pause_edge = true;
        } else pause_edge = false;

        // -- shoot -----------------------------------------------------------
        if (shoot_cooldown > 0) shoot_cooldown -= 1;
        if (shoot_cooldown == 0 and (win.isDown(Key.f) or win.isDown(Key.rbutton))) {
            if (v.raymarch.pick(&world, cam, 100.0)) |p| {
                // Carve slightly past the impact point so the sphere bites
                // into the surface instead of grazing it.
                const b = cam.basis();
                const center = p.point.add(b.forward.scale(0.12));
                if (world.carveSphere(center, 0.3) > 0) shoot_cooldown = 6;
            }
        }

        // -- simulate and draw ----------------------------------------------
        if (!paused) {
            _ = try world.step();
            frame += 1;
        }
        v.raymarch.render(&world, cam, fb);
        drawCrosshair(fb);
        win.present(fb.pixels);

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
}

/// A small crosshair, so it is obvious where a shot will land.
fn drawCrosshair(fb: v.raymarch.Framebuffer) void {
    const cx = fb.width / 2;
    const cy = fb.height / 2;
    const arm = 4;
    var i: u32 = 0;
    while (i <= arm) : (i += 1) {
        if (cx + i < fb.width) fb.at(cx + i, cy).* = 0xffffff;
        if (cx >= i) fb.at(cx - i, cy).* = 0xffffff;
        if (cy + i < fb.height) fb.at(cx, cy + i).* = 0xffffff;
        if (cy >= i) fb.at(cx, cy - i).* = 0xffffff;
    }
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

    var pending: enum { none, frames, width, screenshot, warmup, cam } = .none;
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
