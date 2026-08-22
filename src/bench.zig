//! Benchmark harness.
//!
//! Runs each scene in `scenes` for a fixed frame count and prints the profiler's
//! zones, counters and derived ratios. Built by `zig build bench`, which pins
//! ReleaseFast and enables the fine-grained counters, so the ray-level metrics
//! are always present here.
//!
//! Read the `derived` block first: those ratios say why a cost is what it is.
//! Zone totals say only where the time went.
//!
//! Scenes are fully deterministic -- fixed setup, no RNG, fixed camera -- so a
//! difference between two runs of the same binary is measurement noise, and a
//! difference between builds is a real change.
//!
//! Arguments:
//!
//!   --json           one JSON object per scene per line, for diffing
//!   --scene NAME     run one scene
//!   --frames N       frames per scene (default 180)
//!   --width N        render width; height follows at 16:9
//!   --no-render      simulate only, skipping the renderer
//!   --no-shadows     render without shadow rays
const std = @import("std");
const v = @import("voxel");

const Vec3 = v.math.Vec3;
const IVec3 = v.math.IVec3;

/// One benchmark case: a world to build, a camera to view it from, and a
/// description of what it is meant to stress.
const Scene = struct {
    /// Identifier, matched by `--scene`.
    name: []const u8,
    /// What this case exercises, printed with the results.
    stresses: []const u8,
    /// Builds the world. Must be deterministic.
    setup: *const fn (*v.World) anyerror!void,
    cam: v.view.Camera,
    /// Frames simulated before measurement begins, so start-up transients such
    /// as the first collapse or bodies still falling do not colour the
    /// steady-state figures.
    warmup: usize = 0,
};

const scenes = [_]Scene{
    .{
        .name = "room",
        .stresses = "raymarching a static scene; baseline for render cost",
        .setup = setupRoom,
        .cam = .{ .pos = Vec3.init(10, 6, 12), .yaw = -0.665, .pitch = -0.415 },
    },
    .{
        .name = "room_cut",
        .stresses = "one large fragment falling: collapse, then contacts against static world",
        .setup = setupRoomCut,
        .cam = .{ .pos = Vec3.init(10, 6, 12), .yaw = -0.665, .pitch = -0.415 },
    },
    .{
        .name = "tower",
        .stresses = "many fragments from repeated cuts: labelling, splits, fragment budget",
        .setup = setupTower,
        .cam = .{ .pos = Vec3.init(9, 7, 12), .yaw = -0.5, .pitch = -0.35 },
    },
    .{
        .name = "room_close",
        .stresses = "camera up against a wall: every pixel hits geometry and casts a shadow ray",
        .setup = setupRoom,
        .cam = .{ .pos = Vec3.init(3.0, 1.4, 6.6), .yaw = 0.1, .pitch = -0.1 },
    },
    .{
        .name = "room_inside",
        .stresses = "camera inside the room: long grazing rays along walls",
        .setup = setupRoom,
        .cam = .{ .pos = Vec3.init(3.0, 1.5, 3.0), .yaw = 0.6, .pitch = -0.05 },
    },
    .{
        .name = "pile",
        .stresses = "debris resting on debris: broadphase, contact count, sleeping",
        .setup = setupPile,
        .cam = .{ .pos = Vec3.init(6, 4, 9), .yaw = -0.35, .pitch = -0.35 },
        .warmup = 120,
    },
};

// -- scenes ------------------------------------------------------------------

const room_w = 60;
const room_h = 30;
const room_d = 60;
const wall = 2;

fn buildRoom(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    const c = v.material.concrete;
    body.anchor_below = wall - 1;

    const gpa = world.gpa;
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, 0, 0), IVec3.init(room_w - 1, wall - 1, room_d - 1), c);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, wall, 0), IVec3.init(wall - 1, room_h - 1, room_d - 1), c);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(room_w - wall, wall, 0), IVec3.init(room_w - 1, room_h - 1, room_d - 1), c);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(wall, wall, 0), IVec3.init(room_w - wall - 1, room_h - 1, wall - 1), c);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(wall, wall, room_d - wall), IVec3.init(room_w - wall - 1, room_h - 1, room_d - 1), c);

    try body.refresh(gpa);
    body.dirty = false;
    return id;
}

fn setupRoom(world: *v.World) !void {
    _ = try buildRoom(world);
}

fn setupRoomCut(world: *v.World) !void {
    const room = try buildRoom(world);
    const cut_y = 22;
    var x: i32 = wall;
    while (x <= room_w - wall - 1) : (x += 3) {
        const body = world.get(room) orelse break;
        _ = world.carveSphere(body.voxelCenterWorld(IVec3.init(x, cut_y, wall / 2)), 0.22);
    }
    for ([_]i32{ wall, room_w - wall - 1 }) |edge| {
        var y: i32 = cut_y;
        while (y <= room_h - 1) : (y += 3) {
            const body = world.get(room) orelse break;
            _ = world.carveSphere(body.voxelCenterWorld(IVec3.init(edge, y, wall / 2)), 0.22);
        }
    }
}

/// A tall column cut at regular heights, so one frame's collapse produces a
/// stack of independent fragments.
fn setupTower(world: *v.World) !void {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = 0;
    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(0, 0, 0), IVec3.init(7, 79, 7), v.material.concrete);
    try body.refresh(world.gpa);
    body.dirty = false;

    var y: i32 = 8;
    while (y < 78) : (y += 8) {
        const b = world.get(id) orelse break;
        var x: i32 = 0;
        while (x <= 7) : (x += 3) {
            _ = world.carveSphere(b.voxelCenterWorld(IVec3.init(x, y, 4)), 0.28);
        }
    }
}

/// 72 loose blocks above a static floor, in two layers.
///
/// Stresses the parts that scale with body count: pair broadphase, contact
/// count, and whether bodies resting on other bodies ever sleep.
fn setupPile(world: *v.World) !void {
    const floor = try world.addBody(.static);
    {
        const body = world.get(floor).?;
        body.anchor_below = 1;
        _ = try v.edit.fillBox(world.gpa, body, IVec3.init(-10, 0, -10), IVec3.init(50, 1, 50), v.material.concrete);
        try body.refresh(world.gpa);
        body.dirty = false;
    }

    // 6 x 6 grid of small blocks at two heights: 72 dynamic bodies.
    var layer: i32 = 0;
    while (layer < 2) : (layer += 1) {
        var i: i32 = 0;
        while (i < 6) : (i += 1) {
            var j: i32 = 0;
            while (j < 6) : (j += 1) {
                const id = try world.addBody(.dynamic);
                const body = world.get(id).?;
                _ = try v.edit.fillBox(
                    world.gpa,
                    body,
                    IVec3.init(0, 0, 0),
                    IVec3.init(2, 2, 2),
                    v.material.concrete,
                );
                try body.refresh(world.gpa);
                body.pos = Vec3.init(
                    @as(f32, @floatFromInt(i)) * 0.45 + 1.0,
                    @as(f32, @floatFromInt(layer)) * 0.6 + 0.6,
                    @as(f32, @floatFromInt(j)) * 0.45 + 1.0,
                );
                body.dirty = false;
            }
        }
    }
}

// -- harness -----------------------------------------------------------------

const Options = struct {
    frames: usize = 180,
    res_w: u32 = 480,
    res_h: u32 = 270,
    render: bool = true,
    json: bool = false,
    only: ?[]const u8 = null,
    settings: v.view.Settings = .default,
};

pub fn main(init: std.process.Init.Minimal) !void {
    var debug_allocator: std.heap.DebugAllocator(.{}) = .init;
    defer _ = debug_allocator.deinit();
    const gpa = debug_allocator.allocator();

    var threaded: std.Io.Threaded = .init(gpa, .{
        .environ = init.environ,
        .argv0 = .init(init.args),
    });
    defer threaded.deinit();
    const io = threaded.io();

    const opts = try parseArgs(gpa, init.args);

    var out: std.ArrayList(u8) = .empty;
    defer out.deinit(gpa);

    if (!opts.json) {
        try out.print(gpa, "voxel-destruction bench: {d} frames, {d}x{d}, render {s}, fine counters {}\n", .{
            opts.frames,
            opts.res_w,
            opts.res_h,
            if (opts.render) "on" else "off",
            v.profile.fine,
        });
    }

    for (scenes) |scene| {
        if (opts.only) |name| {
            if (!std.mem.eql(u8, name, scene.name)) continue;
        }
        try runScene(gpa, io, opts, scene, &out);
    }

    std.debug.print("{s}", .{out.items});
}

fn runScene(
    gpa: std.mem.Allocator,
    io: std.Io,
    opts: Options,
    scene: Scene,
    out: *std.ArrayList(u8),
) !void {
    var world = try v.World.init(gpa);
    defer world.deinit();
    try scene.setup(&world);

    // Headless: a device with no surface, rendering into an image nobody
    // presents. Everything the windowed path measures except the swapchain.
    var gpu: ?v.Gpu = if (opts.render)
        v.Gpu.open(gpa, .{ .surface = null }) catch |err| blk: {
            var buf: [256]u8 = undefined;
            std.debug.print("renderer unavailable ({s}); simulating only\n", .{
                v.Gpu.describeError(err, &buf),
            });
            break :blk null;
        }
    else
        null;
    defer if (gpu) |*g| g.close();

    var packed_scene = v.Scene.init(gpa);
    defer packed_scene.deinit();

    // Warm up outside the measured window so start-up transients (the first
    // collapse, bodies still falling) do not colour the steady-state numbers.
    for (0..scene.warmup) |_| _ = try world.step();
    if (gpu) |*g| {
        _ = try packed_scene.update(&world);
        _ = try g.draw(&packed_scene, scene.cam, opts.settings, opts.res_w, opts.res_h, null);
        // Drain the warm-up frame. Readbacks are one frame behind, so leaving
        // it in flight would fold its counters into the first measured frame
        // and report 121 frames of rays across 120 frames.
        g.finish();
    }

    v.profile.beginRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
    for (0..opts.frames) |_| {
        // The frame zone encloses simulate and render, so every other zone's
        // share of the frame is a real percentage.
        const frame_zone = v.profile.begin(.frame);
        _ = try world.step();
        if (gpu) |*g| {
            _ = try packed_scene.update(&world);
            _ = try g.draw(&packed_scene, scene.cam, opts.settings, opts.res_w, opts.res_h, null);
        }
        frame_zone.end();
    }
    // The last frame is still in flight; wait for it so its counters and
    // timestamps land in this window rather than the next one.
    if (gpu) |*g| g.finish();
    v.profile.endRun(std.Io.Timestamp.now(io, .awake).nanoseconds);

    if (opts.json) {
        // One object per line: `zig build bench -- --json > a.jsonl` then diff.
        try out.print(gpa, "{{\"scene\":\"{s}\",\"report\":", .{scene.name});
        try v.profile.reportJson(gpa, out);
        // reportJson ends with "}}\n"; close the wrapper on the same line.
        _ = out.pop();
        try out.appendSlice(gpa, "}\n");
    } else {
        try out.print(gpa, "\n=== {s} ===\n  stresses: {s}\n", .{ scene.name, scene.stresses });
        try v.profile.report(gpa, out);
    }
}

fn parseArgs(gpa: std.mem.Allocator, args: std.process.Args) !Options {
    var opts: Options = .{};
    var it = try args.iterateAllocator(gpa);
    defer it.deinit();
    _ = it.next();

    var pending: enum { none, frames, width, scene } = .none;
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
            .scene => {
                opts.only = try gpa.dupe(u8, arg);
                pending = .none;
                continue;
            },
            .none => {},
        }
        if (std.mem.eql(u8, arg, "--json")) {
            opts.json = true;
        } else if (std.mem.eql(u8, arg, "--no-render")) {
            opts.render = false;
        } else if (std.mem.eql(u8, arg, "--no-shadows")) {
            opts.settings.shadows = false;
        } else if (std.mem.eql(u8, arg, "--frames")) {
            pending = .frames;
        } else if (std.mem.eql(u8, arg, "--width")) {
            pending = .width;
        } else if (std.mem.eql(u8, arg, "--scene")) {
            pending = .scene;
        }
    }
    return opts;
}
