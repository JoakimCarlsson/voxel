//! Command line for the demo.
//!
//! This is the game's surface, not the engine's: the engine is configured
//! through `runtime.Config`, which `modes/interactive.zig` fills in from these.
const std = @import("std");
const v = @import("voxel");

const Vec3 = v.math.Vec3;

/// Everything the command line can set. Defaults are what a bare
/// `zig build run` uses.
pub const Options = struct {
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
    /// Overlay pixel scale. 0 picks one from the window height.
    ui_scale: u32 = 0,
    /// Draw the debug overlay into the screenshot, for checking it without a
    /// display.
    overlay: bool = false,
    /// Wait for vertical blank when presenting.
    vsync: bool = true,
    /// Screenshot camera: x,y,z,yaw,pitch. Defaults to a three-quarter view.
    cam: v.view.Camera = .{
        .pos = Vec3.init(10.0, 6.0, 12.0),
        .yaw = -0.665,
        .pitch = -0.415,
    },
};

/// Where the interactive camera starts: standing inside the room, looking at
/// the front wall.
pub const interactive_camera: v.view.Camera = .{
    .pos = Vec3.init(3.0, 1.7, 11.0),
    .yaw = 0,
    .pitch = -0.05,
};

/// Parse the command line, falling back to `Options` defaults.
///
/// Unrecognised arguments are ignored. A flag expecting a value consumes the
/// next argument; if it is missing or malformed the parse fails rather than
/// silently taking a default.
///
/// The returned `screenshot` path is owned by `gpa` and lives until process
/// exit, which is why nothing frees it.
///
/// Errors: `error.OutOfMemory`, `error.BadCamera` for a `--cam` that is not
/// five comma-separated floats, and the `std.fmt` parse errors for a numeric
/// argument that is not a number.
pub fn parse(gpa: std.mem.Allocator, args: std.process.Args) !Options {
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
