//! Entry point.
//!
//! Parses the command line, picks a run mode and hands off to `modes/`.
//!
//! Three modes, selected by argument:
//!
//!   (default)      open a window and run interactively (Windows only)
//!   --headless     scripted run printing frame statistics
//!   --screenshot P render one frame to a PNG at P and exit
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
//!   --shoot          screenshot: sever a wall before rendering
//!   --warmup N       screenshot: simulate N frames first
//!   --cam x,y,z,yaw,pitch   screenshot camera
const std = @import("std");
const builtin = @import("builtin");
const game = @import("game");

/// Select a run mode from the command line and run it to completion.
///
/// Exactly one mode runs: screenshot if `--screenshot` was given, otherwise
/// headless if `--headless` was given or the target is not Windows, otherwise
/// interactive.
///
/// Errors: whatever the chosen mode returns. The allocator is checked for leaks
/// on the way out.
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

    const opts = try game.options.parse(gpa, init.args);

    if (opts.screenshot) |path| return game.modes.screenshot.run(gpa, io, opts, path);
    if (opts.headless or builtin.os.tag != .windows) {
        return game.modes.headless.run(gpa, io, opts);
    }
    // Comptime, not runtime: `runtime.run` does not exist off Windows, so the
    // call must not be analysed there at all.
    if (comptime builtin.os.tag == .windows) {
        return game.modes.interactive.run(gpa, io, opts);
    }
    unreachable;
}
