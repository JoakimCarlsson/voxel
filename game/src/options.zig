//! Command line for the demo.
//!
//! This is the game's surface, not the engine's: the engine is configured
//! through `runtime.Config`, which `modes/interactive.zig` fills in from these.
const std = @import("std");
const v = @import("voxel");

const Vec3 = v.math.Vec3;

/// Everything the command line can set. Defaults are what a bare `make run`
/// uses.
pub const Options = struct {
    /// Render scale: client resolution is divided by this to get the render
    /// target. The overlay cycles it from 1 to 4.
    render_scale: u32 = 2,
    /// Overlay pixel scale. 0 picks one from the window height.
    ui_scale: u32 = 0,
    /// Wait for vertical blank when presenting.
    vsync: bool = true,
};

/// Where the camera starts: standing inside the room, looking at the front
/// wall.
pub const interactive_camera: v.view.Camera = .{
    .pos = Vec3.init(3.0, 1.7, 11.0),
    .yaw = 0,
    .pitch = -0.05,
};

/// Parse the command line, falling back to `Options` defaults.
///
/// Unrecognised arguments are ignored. `--ui-scale` consumes the next argument;
/// if it is missing or not a number the parse fails rather than silently taking
/// a default.
///
/// Errors: `error.OutOfMemory` from decoding argv, and the `std.fmt` parse
/// errors for a `--ui-scale` that is not a number.
pub fn parse(gpa: std.mem.Allocator, args: std.process.Args) !Options {
    var opts: Options = .{};
    // Windows argv is WTF-16, so decoding it needs an allocator.
    var it = try args.iterateAllocator(gpa);
    defer it.deinit();
    _ = it.next(); // argv[0]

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
