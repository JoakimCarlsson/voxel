//! The platform seam: what a window and input source must provide, and the
//! neutral types they speak in.
//!
//! # The interface
//!
//! A platform backend is a type with these public declarations. `runtime.run`
//! takes the backend as a comptime parameter, so a missing or misspelled
//! declaration is a compile error at the call site.
//!
//!     const Error = ...
//!         Error set `open` may return.
//!
//!     open(Config) Error!Self
//!         Create the window. `Config` is this module's.
//!
//!     close(*Self) void
//!         Destroy it. The backend is `undefined` afterwards.
//!
//!     pump(*Self) bool
//!         Service the platform's event queue once. False means quit.
//!
//!     poll(*Self, pointer_w: u32, pointer_h: u32) Input
//!         One frame's input, in a pointer space `pointer_w` by `pointer_h`.
//!         Consumes the accumulated mouse delta, so call exactly once per
//!         frame, after `pump`.
//!
//!     surfaceSize(*const Self) ?Size
//!         Client area in pixels, or null when there is none to draw into,
//!         which on Win32 is what being minimised looks like.
//!
//!     setTitle(*Self, [*:0]const u8) void
//!         Replace the title. A backend with no title bar ignores it.
//!
//!     handles(*const Self) ?Handles
//!         Native handles a presenting renderer builds a surface from, or null
//!         when this platform has no window to present into.
//!
//! Dispatch must stay comptime; see AGENTS.md invariant 23 and
//! `docs/rendering.md`.
//!
//! # Backends
//!
//!   window.zig    the Win32 window. Windows only.
//!   Headless.zig  no window, no input, a fixed surface size. Every target.
//!
//! Thread safety: none. A backend is used from the thread that created it.
const std = @import("std");

/// What to open. Everything here is a property of the window itself.
pub const Config = struct {
    title: [:0]const u8 = "voxel",
    /// Initial outer size in pixels.
    width: u32 = 1280,
    height: u32 = 720,
};

/// Client area size in pixels.
pub const Size = struct { w: u32, h: u32 };

/// A point in the pointer space `poll` was given.
pub const Point = struct { x: i32, y: i32 };

/// Pointer movement since the previous `poll`, in screen pixels.
pub const Delta = struct { dx: f32 = 0, dy: f32 = 0 };

/// Native handles a renderer creates a presentation surface from.
///
/// Win32 only: a backend on another windowing system cannot fill these.
pub const Handles = struct {
    hinstance: *anyopaque,
    hwnd: *anyopaque,
};

/// Every key and button the engine can be asked about.
///
/// A closed set. Each backend maps every member to its own scancode, so adding
/// one here without adding its code to each backend fails to compile.
pub const Key = enum {
    escape,
    space,
    left,
    up,
    right,
    down,
    shift,
    control,
    lmb,
    rmb,
    a,
    c,
    d,
    f,
    g,
    r,
    s,
    w,
    p,
    f1,
};

/// One frame's input, sampled once by `poll`.
///
/// A snapshot: every reader in a frame sees the same keys, and `delta` is the
/// movement since the previous `poll` however many times it is read.
pub const Input = struct {
    /// Keys and buttons held when the frame was polled.
    keys: std.EnumSet(Key) = .initEmpty(),
    /// Pointer position in the polled pointer space, or null when it is outside
    /// the window.
    mouse: ?Point = null,
    /// Pointer movement since the previous poll, in screen pixels.
    delta: Delta = .{},

    /// Whether `key` was held when this frame was polled.
    pub fn isDown(self: Input, key: Key) bool {
        return self.keys.contains(key);
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "an unpolled input reports nothing held" {
    const input: Input = .{};
    for (std.enums.values(Key)) |key| try testing.expect(!input.isDown(key));
    try testing.expect(input.mouse == null);
}

test "a key set reports only what was put in it" {
    var input: Input = .{};
    input.keys.insert(.w);
    input.keys.insert(.shift);
    try testing.expect(input.isDown(.w));
    try testing.expect(input.isDown(.shift));
    try testing.expect(!input.isDown(.s));
}
