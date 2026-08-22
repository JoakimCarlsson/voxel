//! v0.1 demo: one room, one material, spherical destruction, connectivity split
//! into rigid bodies, greedy meshes written out as OBJ.
//!
//! The success criterion from the design: shoot through a wall and watch the
//! unsupported part fall. That is what this runs, and it reports the numbers
//! that say whether it happened.
const std = @import("std");
const v = @import("voxel");

const Vec3 = v.math.Vec3;
const IVec3 = v.math.IVec3;

/// Room dimensions in voxels. At 0.1 m per voxel this is a 6 x 3 x 6 m room.
const room_w = 60;
const room_h = 30;
const room_d = 60;
const wall = 2;

/// Height at which the shots sever the front wall.
const cut_y = 22;

const Options = struct {
    frames: usize = 300,
    out_dir: ?[]const u8 = "out",
};

pub fn main(init: std.process.Init.Minimal) !void {
    var debug_allocator: std.heap.DebugAllocator(.{}) = .init;
    defer _ = debug_allocator.deinit();
    const gpa = debug_allocator.allocator();

    // Concurrency and file I/O both come through `std.Io` in 0.16. Threading is
    // not used yet, but this is the handle the parallel phases will take.
    var threaded: std.Io.Threaded = .init(gpa, .{
        .environ = init.environ,
        .argv0 = .init(init.args),
    });
    defer threaded.deinit();
    const io = threaded.io();

    const opts = try parseArgs(gpa, init.args);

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
        log("  chunk size    {d}^3 ({d} bytes material + {d} bytes occupancy)", .{
            v.Chunk.dim,
            v.Chunk.voxel_count,
            v.Chunk.row_count * @sizeOf(v.Chunk.Row),
        });
        log("  surface       {d} voxels of {d} ({d:.1}%)", .{
            body.surface.items.len,
            body.grid.solid,
            100.0 * @as(f32, @floatFromInt(body.surface.items.len)) /
                @as(f32, @floatFromInt(body.grid.solid)),
        });
    }

    try maybeExport(gpa, io, &world, opts.out_dir, "00-intact.obj");

    // -- shot one: a hole, which must NOT collapse anything ------------------
    //
    // The wall is still connected around the hole, so a correct collapse pass
    // produces no fragments here. This is the case that catches an over-eager
    // labeller.
    log("", .{});
    log("shot 1: single sphere through the front wall", .{});
    {
        const body = world.get(room).?;
        const center = body.voxelCenterWorld(IVec3.init(room_w / 2, 12, wall / 2));
        const removed = world.carveSphere(center, 0.45);
        const stats = try world.step();
        log("  removed {d} voxels -> splits {d}, fragments {d}", .{
            removed,
            stats.splits,
            stats.fragments_created,
        });
    }
    try maybeExport(gpa, io, &world, opts.out_dir, "01-holed.obj");

    // -- shot two: sever the top of the front wall ---------------------------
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

    // Record where the fragments started, so we can prove they fell.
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
    try maybeExport(gpa, io, &world, opts.out_dir, "02-severed.obj");

    // -- simulate ------------------------------------------------------------
    log("", .{});
    log("simulating {d} frames", .{opts.frames});
    log("  {s:>5} {s:>7} {s:>7} {s:>6} {s:>6} {s:>9} {s:>8} {s:>7}", .{
        "frame", "bodies", "dynamic", "awake", "sleep", "contacts", "warm", "pen(mm)",
    });

    var worst_frame_ns: i96 = 0;
    var total_ns: i96 = 0;

    for (0..opts.frames) |i| {
        const t0 = std.Io.Timestamp.now(io, .awake).nanoseconds;
        const stats = try world.step();
        const dt_ns = std.Io.Timestamp.now(io, .awake).nanoseconds - t0;
        total_ns += dt_ns;
        worst_frame_ns = @max(worst_frame_ns, dt_ns);

        if (i % 30 == 0 or i + 1 == opts.frames) {
            log("  {d:>5} {d:>7} {d:>7} {d:>6} {d:>6} {d:>9} {d:>8} {d:>7.2}", .{
                stats.frame,
                stats.bodies,
                stats.dynamic,
                stats.awake,
                stats.asleep,
                stats.contacts,
                stats.warm_started,
                stats.max_penetration * 1000.0,
            });
        }
    }

    try maybeExport(gpa, io, &world, opts.out_dir, "03-settled.obj");

    // -- verdict -------------------------------------------------------------
    log("", .{});
    log("result", .{});
    log("  frame time    mean {d:.3} ms, worst {d:.3} ms", .{
        @as(f64, @floatFromInt(total_ns)) / @as(f64, @floatFromInt(@max(opts.frames, 1))) / 1e6,
        @as(f64, @floatFromInt(worst_frame_ns)) / 1e6,
    });

    if (world.get(tracked)) |body| {
        const dropped = start_y - body.pos.y;
        log("  largest fragment {d} voxels, fell {d:.3} m, {s}", .{
            body.grid.solid,
            dropped,
            if (body.asleep) "at rest" else "still moving",
        });
        if (dropped > 0.1) {
            log("  PASS: the unsupported section came free and fell", .{});
        } else {
            log("  FAIL: the fragment did not fall", .{});
        }
    } else if (collapse.fragments_created > 0) {
        log("  fragments were created but the tracked one is gone", .{});
    } else {
        log("  FAIL: severing the wall produced no fragment", .{});
    }
}

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}

fn parseArgs(gpa: std.mem.Allocator, args: std.process.Args) !Options {
    var opts: Options = .{};
    // Windows argv is WTF-16, so decoding it needs an allocator.
    var it = try args.iterateAllocator(gpa);
    defer it.deinit();
    _ = it.next(); // argv[0]

    var want_frames = false;
    while (it.next()) |arg| {
        if (want_frames) {
            opts.frames = try std.fmt.parseInt(usize, arg, 10);
            want_frames = false;
        } else if (std.mem.eql(u8, arg, "--frames")) {
            want_frames = true;
        } else if (std.mem.eql(u8, arg, "--no-obj")) {
            opts.out_dir = null;
        }
    }
    return opts;
}

/// Floor plus four walls, anchored to the floor. No ceiling, so the result is
/// easy to look at.
fn buildRoom(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    const concrete = v.material.concrete;

    // Anything in the floor slab counts as anchored: this is what holds the
    // building up, and everything that loses its path to it falls.
    body.anchor_below = wall - 1;

    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(0, 0, 0), IVec3.init(room_w - 1, wall - 1, room_d - 1), concrete);

    // Side walls (full depth), then front and back walls between them.
    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(0, wall, 0), IVec3.init(wall - 1, room_h - 1, room_d - 1), concrete);
    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(room_w - wall, wall, 0), IVec3.init(room_w - 1, room_h - 1, room_d - 1), concrete);
    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(wall, wall, 0), IVec3.init(room_w - wall - 1, room_h - 1, wall - 1), concrete);
    _ = try v.edit.fillBox(world.gpa, body, IVec3.init(wall, wall, room_d - wall), IVec3.init(room_w - wall - 1, room_h - 1, room_d - 1), concrete);

    try body.refresh(world.gpa);
    body.dirty = false;
    return id;
}

const Sweep = struct { removed: u32 = 0, shots: u32 = 0 };

/// Cut the top of the front wall free: a horizontal slot across it, then a
/// vertical cut at each end to separate it from the side walls.
///
/// All of it is sphere carves, so the break edge is ragged rather than a clean
/// plane -- which is the point of doing destruction this way.
fn severFrontWall(world: *v.World, room: v.Body.Id) !Sweep {
    var out: Sweep = .{};
    const radius = 0.22; // just over two voxels

    // Horizontal slot at cut_y, across the front wall.
    var x: i32 = wall;
    while (x <= room_w - wall - 1) : (x += 3) {
        const body = world.get(room) orelse break;
        const c = body.voxelCenterWorld(IVec3.init(x, cut_y, wall / 2));
        out.removed += world.carveSphere(c, radius);
        out.shots += 1;
    }

    // Vertical cuts at both ends, from the slot up to the top of the wall.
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

fn maybeExport(
    gpa: std.mem.Allocator,
    io: std.Io,
    world: *v.World,
    dir: ?[]const u8,
    name: []const u8,
) !void {
    const d = dir orelse return;
    std.Io.Dir.cwd().createDirPath(io, d) catch {};

    var path_buf: [512]u8 = undefined;
    const path = try std.fmt.bufPrint(&path_buf, "{s}/{s}", .{ d, name });

    const stats = try v.obj.writeWorldToFile(gpa, io, world, path);
    log("  wrote {s}: {d} bodies, {d} quads for {d} voxel faces ({d:.1}x merge)", .{
        path,
        stats.bodies,
        stats.quads,
        stats.faces,
        stats.mergeRatio(),
    });
}
