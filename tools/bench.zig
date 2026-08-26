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
//! A scene with `queries` set also fires that many CPU raycasts per frame,
//! after the step, which is what `query_aabb_tests_per_ray` and `us_per_query`
//! describe. `grid_rows_scanned` must stay at 0 with them on.
//!
//! Scenes are fully deterministic -- fixed setup, no RNG, fixed camera -- so a
//! difference between two runs of the same binary is measurement noise, and a
//! difference between builds is a real change.
//!
//! Results are written to stdout and diagnostics to stderr, so redirecting
//! stdout to a file captures the report and nothing else.
//!
//! Arguments:
//!
//!   --json           one JSON object per scene per line, for diffing
//!   --scene NAME     run one scene
//!   --frames N       frames per scene (default 180)
//!   --width N        render width; height follows at 16:9
//!   --no-render      simulate only, skipping the renderer
//!   --no-shadows     render without shadow rays
//!   --no-ao          render without ambient occlusion
//!   --no-reflections render without traced reflections
//!   --threads N      simulation worker tasks; 0 picks one per logical CPU
const std = @import("std");
const v = @import("voxel");
const game_scenes = @import("game").scenes;
const game_yard = @import("game").yard;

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
    /// as the first collapse, bodies still falling, or the debris phase merging
    /// and settling them do not colour the steady-state figures.
    ///
    /// Run with more `--frames` than this hides to measure the transient itself.
    warmup: usize = 0,
    /// CPU spatial queries fired per frame, after the step and before the
    /// render. Zero leaves the query counters out of the report entirely.
    ///
    /// The rays fan out from one point over a fixed lattice of directions, so
    /// the set is the same every frame and on every run.
    queries: u32 = 0,
    /// Where the query rays start, in world metres.
    query_origin: Vec3 = Vec3.zero,
    /// What the fan of query rays is aimed at, in world metres. Aim it at
    /// geometry: a fan into empty sky measures the broadphase and nothing else.
    query_target: Vec3 = Vec3.zero,
    /// Carves fired per frame, before the step, as a player holding the trigger
    /// does. Zero fires none.
    ///
    /// This is what puts a body in the dirty set every frame, so it is the only
    /// way the bench measures collapse as a per-frame cost rather than as a
    /// one-off averaged over a quiet window.
    shots: u32 = 0,
    /// Where the first shot lands, in world metres.
    shot_origin: Vec3 = Vec3.zero,
    /// How far each successive shot of a frame steps along, in world metres, so
    /// the trigger walks a line rather than deepening one hole.
    shot_step: Vec3 = Vec3.zero,
    /// Radius of each carve, in metres.
    shot_radius: f32 = 0.3,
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
        .name = "garden",
        .stresses = "the tree's canopy: thousands of small leaf clusters, and a second body to clip against",
        .setup = setupGarden,
        .cam = .{ .pos = Vec3.init(11, 4, 13), .yaw = -0.675, .pitch = -0.2 },
    },
    .{
        .name = "mixed",
        .stresses = "concrete beside wood: per-material friction, restitution and dust threshold",
        .setup = setupMixed,
        .cam = .{ .pos = Vec3.init(3.2, 2.6, 6.0), .yaw = -0.15, .pitch = -0.30 },
    },
    .{
        .name = "cantilever",
        .stresses = "a beam longer than its material can carry: the load solve, and failure at the anchor rather than the free end",
        .setup = setupCantilever,
        .cam = .{ .pos = Vec3.init(6, 6, 14), .yaw = -0.25, .pitch = -0.20 },
    },
    .{
        .name = "overload",
        .stresses = "a column above its own crush height: the load solve failing at the base",
        .setup = setupOverload,
        .cam = .{ .pos = Vec3.init(6, 4, 10), .yaw = -0.35, .pitch = -0.15 },
    },
    .{
        .name = "yard",
        .stresses = "the whole demo map standing still: raymarching a site of 217k voxels, and the load solve over all of it",
        .setup = setupYard,
        .cam = .{ .pos = Vec3.init(21.0, 11.0, -5.0), .yaw = 2.34, .pitch = -0.58 },
    },
    .{
        .name = "yard_cut",
        .stresses = "two of the tower's four walls cut away: collapse over a large body, then a tall shaft falling and breaking on landing",
        .setup = setupYardCut,
        .cam = .{ .pos = Vec3.init(21.0, 11.0, -5.0), .yaw = 2.34, .pitch = -0.58 },
    },
    .{
        .name = "yard_shots",
        .stresses = "a player holding the trigger, cutting a slot across the tower's front wall: every frame dirties the body, so collapse, the load solve and refresh all run every frame, and the wall above eventually goes",
        .setup = setupYard,
        .cam = .{ .pos = Vec3.init(21.0, 11.0, -5.0), .yaw = 2.34, .pitch = -0.58 },
        .shots = 1,
        .shot_origin = Vec3.init(7.6, 1.4, 5.3),
        .shot_step = Vec3.init(0.01, 0.0, 0.0),
        .shot_radius = 0.3,
    },
    .{
        .name = "yard_teardown",
        .stresses = "the tower cut loose and the trigger held on a warehouse at the same time: collapse, the load solve, impact fracture and the contact solve all busy every frame",
        .setup = setupYardCut,
        .cam = .{ .pos = Vec3.init(21.0, 11.0, -5.0), .yaw = 2.34, .pitch = -0.58 },
        .shots = 2,
        .shot_origin = Vec3.init(0.8, 1.2, 4.7),
        .shot_step = Vec3.init(0.011, 0.0, 0.0),
        .shot_radius = 0.3,
    },
    .{
        .name = "felled",
        .stresses = "the demo tree cut off at its foot: the impact solve, and what a falling body does to itself when it lands",
        .setup = setupFelled,
        .cam = .{ .pos = Vec3.init(11, 4, 13), .yaw = -0.675, .pitch = -0.2 },
    },
    .{
        .name = "pile",
        .stresses = "debris resting on debris: broadphase, ray tests, the settled steady state",
        .setup = setupPile,
        .cam = .{ .pos = Vec3.init(6, 4, 9), .yaw = -0.35, .pitch = -0.35 },
        .warmup = 480,
        .queries = 256,
        .query_origin = Vec3.init(6, 4, 9),
        .query_target = Vec3.init(1.5, 1.0, 1.5),
    },
};

/// The one view a bench frame submits: the scene's fixed camera, the run's
/// settings, and the render size the command line asked for.
fn benchView(scene: Scene, opts: Options) v.view.View {
    return .{
        .camera = scene.cam,
        .settings = opts.settings,
        .width = opts.res_w,
        .height = opts.res_h,
    };
}

/// Carve `scene.shots` spheres along the scene's shot line, walking one further
/// step out of `shot_origin` every frame.
///
/// A shot that removes nothing still costs the sweep, which is what a player
/// firing past the geometry costs. The frame index is what makes the line walk,
/// so the sequence is the same on every run.
fn fireShots(world: *v.World, scene: Scene, frame: usize) void {
    for (0..scene.shots) |i| {
        const step = @as(f32, @floatFromInt(frame * scene.shots + i));
        _ = world.carveSphere(scene.shot_origin.add(scene.shot_step.scale(step)), scene.shot_radius);
    }
}

/// Fire `count` CPU raycasts from `origin`, fanned around the direction of
/// `target`.
///
/// The directions come from an integer lattice, so the same build fires the
/// same rays every frame and every run. The results are discarded; the
/// profiler is what records the cost.
fn fireQueries(world: *v.World, origin: Vec3, target: Vec3, count: u32) void {
    const side: u32 = 16;
    const spread: f32 = 0.35;
    const forward = target.sub(origin).normalize();
    const right = forward.cross(Vec3.init(0, 1, 0)).normalize();
    const up = right.cross(forward);

    for (0..count) |i| {
        const ix = @as(f32, @floatFromInt(i % side)) / @as(f32, side - 1) * 2.0 - 1.0;
        const iy = @as(f32, @floatFromInt(i / side % side)) / @as(f32, side - 1) * 2.0 - 1.0;
        const dir = forward
            .add(right.scale(ix * spread))
            .add(up.scale(iy * spread))
            .normalize();
        _ = world.raycast(.{ .origin = origin, .dir = dir, .max_distance = 100 }, .{});
    }
}

// -- scenes ------------------------------------------------------------------
//
// `room`, `room_cut` and `garden` come from the game, so the numbers describe
// the geometry the game runs, and `garden` is the whole of it. `tower` and
// `pile` are bench fixtures that no game builds; they exist to stress labelling
// and the contact solver.

fn setupRoom(world: *v.World) !void {
    _ = try game_scenes.room(world);
}

fn setupRoomCut(world: *v.World) !void {
    const room = try game_scenes.room(world);
    _ = game_scenes.severFrontWall(world, room);
}

/// A tall column cut at regular heights, so one frame's collapse produces a
/// stack of independent fragments.
/// The whole demo scene the game builds: house, tree and crates.
fn setupGarden(world: *v.World) !void {
    _ = try game_scenes.room(world);
    _ = try game_scenes.tree(world);
    try game_scenes.crates(world);
}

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

/// A wooden support column standing on a static concrete floor, with a beam
/// running out of its top far enough that the load arriving at the column is
/// past what wood carries.
///
/// The column and its beam are one body, anchored only at the column's foot.
/// Left dirty, so the first step stresses it. The column base erodes over four
/// passes before the beam separates, and the floor catches what comes off.
fn setupYard(world: *v.World) !void {
    _ = try game_yard.yard(world);
}

fn setupYardCut(world: *v.World) !void {
    _ = game_yard.severTower(world, (try game_yard.yard(world)).tower);
}

fn setupCantilever(world: *v.World) !void {
    try stressFloor(world, IVec3.init(-20, 0, -20), IVec3.init(180, 1, 20));

    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = 2;
    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(0, 2, 0), IVec3.init(3, 42, 3), v.material.wood);
    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(4, 39, 0), IVec3.init(160, 42, 3), v.material.wood);
    try body.refresh(world.gpa);
    body.dirty = true;
}

/// A single wooden column taller than wood's strength lets it stand, on the same
/// floor `cantilever` uses.
///
/// Left dirty so the first step stresses it. Fails at the base.
fn setupOverload(world: *v.World) !void {
    try stressFloor(world, IVec3.init(-20, 0, -20), IVec3.init(40, 1, 40));

    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = 2;
    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(0, 2, 0), IVec3.init(3, 601, 3), v.material.wood);
    try body.refresh(world.gpa);
    body.dirty = true;
}

/// The demo house and its tree, with the trunk severed just above the lawn.
///
/// The tree topples as one body, lands on the garden, and fractures itself where
/// its mass funnels. Exercises the impact phase and the collapse that follows
/// it.
fn setupFelled(world: *v.World) !void {
    _ = try game_scenes.room(world);
    _ = game_scenes.severTrunk(world, try game_scenes.tree(world));
}

/// A static concrete slab from `lo` to `hi`, anchored through its whole depth
/// and left clean. The stress scenes drop debris onto it.
fn stressFloor(world: *v.World, lo: IVec3, hi: IVec3) !void {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = hi.y;
    _ = try v.edit.fillBox(world.gpa, body, lo, hi, v.material.concrete);
    try body.refresh(world.gpa);
    body.dirty = false;
}

/// Two equal stacks dropped from the same height onto a static concrete floor,
/// concrete on the left and wood on the right.
///
/// The only difference between the stacks is the material, so a counter that
/// separates them is per-material behaviour and nothing else.
fn setupMixed(world: *v.World) !void {
    const floor = try world.addBody(.static);
    {
        const body = world.get(floor).?;
        body.anchor_below = 1;
        _ = try v.edit.fillBox(world.gpa, body, IVec3.init(-20, 0, -20), IVec3.init(60, 1, 60), v.material.concrete);
        try body.refresh(world.gpa);
        body.dirty = false;
    }

    try dropStack(world, v.material.concrete, 0.6);
    try dropStack(world, v.material.wood, 2.4);
}

/// Six blocks of one material in two layers, above the floor at `x`.
///
/// Given a sideways velocity so the stack slides as well as falls: friction is
/// what separates the two materials once they land, and a stack dropped
/// straight down would only show restitution.
fn dropStack(world: *v.World, mat: u8, x: f32) !void {
    var layer: i32 = 0;
    while (layer < 2) : (layer += 1) {
        var j: i32 = 0;
        while (j < 3) : (j += 1) {
            const id = try world.addBody(.dynamic);
            const body = world.get(id).?;
            _ = try v.edit.fillBox(
                world.gpa,
                body,
                IVec3.init(0, 0, 0),
                IVec3.init(2, 2, 2),
                mat,
            );
            try body.refresh(world.gpa);
            body.pos = Vec3.init(
                x,
                @as(f32, @floatFromInt(layer)) * 0.5 + 1.2,
                @as(f32, @floatFromInt(j)) * 0.45 + 1.0,
            );
            body.vel = Vec3.init(1.5, 0, 0);
            body.dirty = false;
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
    /// Worker tasks for the simulation's parallel phases. 0 means one per
    /// logical CPU.
    threads: u32 = 0,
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
        try out.print(gpa, "voxel-destruction bench: {d} frames, {d}x{d}, render {s}, {d} sim threads, fine counters {}\n", .{
            opts.frames,
            opts.res_w,
            opts.res_h,
            if (opts.render) "on" else "off",
            v.World.workerCount(opts.threads),
            v.profile.fine,
        });
    }

    for (scenes) |scene| {
        if (opts.only) |name| {
            if (!std.mem.eql(u8, name, scene.name)) continue;
        }
        try runScene(gpa, io, opts, scene, &out);
    }

    try std.Io.File.stdout().writeStreamingAll(io, out.items);
}

/// Build one scene, run it for `opts.frames` frames, and append its report to
/// `out`.
///
/// Warms up for `scene.warmup` frames before the measurement window opens. A
/// renderer that will not open is reported on stderr and the scene simulates
/// without one, so a machine with no Vulkan driver still produces the physics
/// numbers.
///
/// Errors: `error.OutOfMemory`, and whatever `World.step` returns.
fn runScene(
    gpa: std.mem.Allocator,
    io: std.Io,
    opts: Options,
    scene: Scene,
    out: *std.ArrayList(u8),
) !void {
    var world = try v.World.init(gpa);
    defer world.deinit();
    try world.useThreads(io, v.World.workerCount(opts.threads));
    try scene.setup(&world);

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

    var packed_scene = try v.Scene.init(gpa);
    defer packed_scene.deinit();

    for (0..scene.warmup) |_| _ = try world.step();
    if (gpu) |*g| {
        _ = try packed_scene.update(&world);
        _ = try g.draw(&packed_scene, &.{benchView(scene, opts)}, null);
        g.finish();
    }

    v.profile.beginRun(std.Io.Timestamp.now(io, .awake).nanoseconds);
    for (0..opts.frames) |frame| {
        const frame_zone = v.profile.begin(.frame);
        if (scene.shots > 0) fireShots(&world, scene, frame);
        _ = try world.step();
        if (scene.queries > 0) fireQueries(&world, scene.query_origin, scene.query_target, scene.queries);
        if (gpu) |*g| {
            _ = try packed_scene.update(&world);
            _ = try g.draw(&packed_scene, &.{benchView(scene, opts)}, null);
        }
        frame_zone.end();
    }
    if (gpu) |*g| g.finish();
    v.profile.endRun(std.Io.Timestamp.now(io, .awake).nanoseconds);

    if (opts.json) {
        try out.print(gpa, "{{\"scene\":\"{s}\",\"report\":", .{scene.name});
        try v.profile.reportJson(gpa, out);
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

    var pending: enum { none, frames, width, scene, threads } = .none;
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
            .threads => {
                opts.threads = try std.fmt.parseInt(u32, arg, 10);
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
        } else if (std.mem.eql(u8, arg, "--no-ao")) {
            opts.settings.ambient_occlusion = false;
        } else if (std.mem.eql(u8, arg, "--no-reflections")) {
            opts.settings.reflections = false;
        } else if (std.mem.eql(u8, arg, "--frames")) {
            pending = .frames;
        } else if (std.mem.eql(u8, arg, "--width")) {
            pending = .width;
        } else if (std.mem.eql(u8, arg, "--scene")) {
            pending = .scene;
        } else if (std.mem.eql(u8, arg, "--threads")) {
            pending = .threads;
        }
    }
    return opts;
}
