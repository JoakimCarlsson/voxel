//! Command line for the demo.
//!
//! This is the game's surface, not the engine's: the engine is configured
//! through `runtime.Config`, which `modes/interactive.zig` fills in from these.
const std = @import("std");
const v = @import("engine");
const runtime = @import("runtime");

const Vec3 = v.math.Vec3;

/// Everything the command line can set. Defaults are what a bare `make run`
/// uses.
pub const Options = struct {
    /// Render scale, or null to leave `runtime.Config`'s default alone. The
    /// client resolution is divided by this to get the render target; the
    /// overlay cycles it from 1 to 4 at run time.
    render_scale: ?u32 = null,
    /// Overlay pixel scale. 0 picks one from the window height.
    ui_scale: u32 = 0,
    /// Wait for vertical blank when presenting.
    vsync: bool = true,
};

/// Where the player's eye starts: out on the path, facing the front of the
/// house.
pub const interactive_camera: v.view.Camera = .{
    .pos = Vec3.init(2.4, 1.7, -6.0),
    .yaw = std.math.pi,
    .pitch = -0.05,
};

/// A fixed eye above and to the side of the scene, the second camera the demo
/// owns. `C` switches to it; it does not move.
pub const overview_camera: v.view.Camera = .{
    .pos = Vec3.init(12, 9, 14),
    .yaw = -0.72,
    .pitch = -0.5,
};

/// Parse the command line, falling back to `Options` defaults.
///
/// Skips argv[0]. Unrecognised arguments are ignored. `--ui-scale` consumes the next argument;
/// if it is missing or not a number the parse fails rather than silently taking
/// a default.
///
/// Errors: `error.OutOfMemory` from decoding argv, and the `std.fmt` parse
/// errors for a `--ui-scale` that is not a number.
pub fn parse(gpa: std.mem.Allocator, args: std.process.Args) !Options {
    var opts: Options = .{};
    var it = try args.iterateAllocator(gpa);
    defer it.deinit();
    _ = it.next();

    var pending: enum { none, ui_scale } = .none;
    while (it.next()) |arg| {
        switch (pending) {
            .ui_scale => {
                opts.ui_scale = try std.fmt.parseInt(u32, arg, 10);
                pending = .none;
                continue;
            },
            .none => {},
        }
        if (std.mem.eql(u8, arg, "--native")) {
            opts.render_scale = 1;
        } else if (std.mem.eql(u8, arg, "--no-vsync")) {
            opts.vsync = false;
        } else if (std.mem.eql(u8, arg, "--ui-scale")) {
            pending = .ui_scale;
        }
    }
    return opts;
}
