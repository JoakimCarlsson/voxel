//! Entry point.
//!
//! Parses the command line and opens the window. Windows only: the window is
//! raw Win32, and there is no other mode to fall back to.
//!
//! Arguments:
//!
//!   --native         render at full window resolution
//!   --no-vsync       present as fast as the device will
//!   --ui-scale N     overlay pixel scale; 0 derives one from window height
const std = @import("std");
const builtin = @import("builtin");
const game = @import("game");

comptime {
    if (builtin.os.tag != .windows) {
        @compileError("the demo is Windows only; the engine package builds anywhere");
    }
}

/// Open the window and run until it is closed.
///
/// Errors: whatever the interactive mode returns. The allocator is checked for
/// leaks on the way out.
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
    return game.modes.interactive.run(gpa, io, opts);
}
