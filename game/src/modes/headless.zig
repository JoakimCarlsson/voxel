//! A scripted run with no window and no device, printing frame statistics.
//!
//! Two shots: one that must NOT collapse anything, and one that must. The
//! second is the case the whole engine exists for, so this mode ends with an
//! explicit PASS or FAIL rather than leaving the reader to judge the numbers.
//!
//! Also the fallback on a non-Windows target, where there is no window to open.
const std = @import("std");
const v = @import("voxel");

const options = @import("../options.zig");
const scenes = @import("../scenes.zig");

const IVec3 = v.math.IVec3;

/// Build the room, fire two scripted shots and simulate `opts.frames` frames,
/// printing per-frame statistics and a final PASS or FAIL.
///
/// Opens no window and no device, so this runs anywhere. Writes OBJ snapshots
/// to `out/` when `opts.write_obj` is set.
///
/// Errors: `error.OutOfMemory`, and file errors when writing OBJ.
pub fn run(gpa: std.mem.Allocator, io: std.Io, opts: options.Options) !void {
    var world = try v.World.init(gpa);
    defer world.deinit();

    const room = try scenes.room(&world);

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
        const center = body.voxelCenterWorld(IVec3.init(scenes.room_w / 2, 12, scenes.wall / 2));
        const removed = world.carveSphere(center, 0.45);
        const stats = try world.step();
        log("  removed {d} voxels -> splits {d}, fragments {d}", .{
            removed, stats.splits, stats.fragments_created,
        });
    }

    // Shot two: sever the top of the front wall.
    log("", .{});
    log("shot 2: sweep that severs the top of the front wall", .{});
    const severed = scenes.severFrontWall(&world, room);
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

fn maybeExport(
    gpa: std.mem.Allocator,
    io: std.Io,
    world: *v.World,
    opts: options.Options,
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

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}
