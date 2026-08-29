//! The native handles a presenting renderer builds a surface from.
//!
//! Borrowed: the window owns them and outlives every surface built from them.
//!
//! A windowing system is one variant here; a caller switches on it to build its
//! surface. `platform` never names Vulkan; see AGENTS.md invariant 24.
const std = @import("std");

pub const WindowHandle = union(enum) {
    win32: Win32,

    pub const Win32 = struct {
        hinstance: *anyopaque,
        hwnd: *anyopaque,
    };
};

// -- tests -------------------------------------------------------------------

test "a handle reports the windowing system it came from" {
    var instance: u8 = 0;
    var window: u8 = 0;
    const handle: WindowHandle = .{ .win32 = .{ .hinstance = &instance, .hwnd = &window } };
    try std.testing.expect(handle == .win32);
    try std.testing.expectEqual(@as(*anyopaque, &window), handle.win32.hwnd);
}
