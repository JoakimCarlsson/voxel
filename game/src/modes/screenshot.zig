//! Render one frame to a PNG and exit.
//!
//! No window, so this works over a remote session and in CI. It opens a device
//! without a surface, which is what `Gpu.open` with a null surface is for.
const std = @import("std");
const v = @import("voxel");

const options = @import("../options.zig");
const scenes = @import("../scenes.zig");
const Player = @import("../Player.zig");

/// Render one frame to a PNG at `path` and return.
///
///   path: written unconditionally; an existing file is replaced
///
/// Opens a device with no surface, so no window is needed. With
/// `opts.overlay` the image is not reproducible: the panel draws live timings.
///
/// Errors: `Gpu.open` failures, `error.OutOfMemory`, and file errors.
pub fn run(gpa: std.mem.Allocator, io: std.Io, opts: options.Options, path: []const u8) !void {
    var world = try v.World.init(gpa);
    defer world.deinit();
    const room = try scenes.room(&world);

    if (opts.shoot) {
        const s = scenes.severFrontWall(&world, room);
        log("severed {d} voxels in {d} carves", .{ s.removed, s.shots });
    }
    for (0..opts.warmup) |_| _ = try world.step();

    var gpu = v.Gpu.open(gpa, .{ .surface = null }) catch |err| {
        return v.runtime.reportGpuError(err);
    };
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
    Player.drawCrosshair(&shot_canvas);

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

fn log(comptime fmt: []const u8, args: anytype) void {
    std.debug.print(fmt ++ "\n", args);
}
