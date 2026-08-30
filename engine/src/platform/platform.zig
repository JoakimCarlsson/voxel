//! `platform` is L1: the engine's only contact with the operating system.
//!
//! It depends on `core` and nothing else, and it **never mentions Vulkan**. The
//! OS window is owned here; the surface built from its native handle is owned
//! by the renderer's Vulkan backend. See AGENTS.md invariant 24.
//!
//! # The interface
//!
//! A platform backend is a type with these public declarations. `runtime.run`
//! takes the backend as a comptime parameter, so a missing or misspelled
//! declaration is a compile error at the call site.
//!
//!     const Error = ...
//!         Error set `open` may return, on top of `OutOfMemory`.
//!
//!     open(std.mem.Allocator, Config) !*Self
//!         Create the window and show it. Heap allocated: the OS message loop
//!         holds the address, so it must not move for the window's lifetime.
//!
//!     close(*Self) void
//!         Destroy it and free it. The pointer is dangling afterwards.
//!
//!     pollEvents(*Self) []const Event
//!         Service the OS message queue once and return what happened since the
//!         previous call. The slice is owned by the backend and is invalidated
//!         by the next call.
//!
//!     poll(*Self, pointer_w: u32, pointer_h: u32) Input
//!         One frame's key and pointer snapshot, in a pointer space
//!         `pointer_w` by `pointer_h`. Consumes the accumulated mouse delta, so
//!         call exactly once per frame, after `pollEvents`.
//!
//!     setPointerLock(*Self, bool) void
//!         Hold the pointer for mouse look, or release it. While held the
//!         cursor is hidden and confined, and `Input.delta` keeps reporting
//!         movement past the edges of the screen; `Input.mouse` is meaningless
//!         and a caller that needs a pointer must release first. Idempotent, so
//!         a caller may assert the state it wants every frame. A backend with
//!         no pointer ignores it.
//!
//!     surfaceSize(*const Self) ?Size
//!         Client area in pixels, or null when there is none to draw into,
//!         which on Win32 is what being minimised looks like.
//!
//!     setTitle(*Self, [*:0]const u8) void
//!         Replace the title. A backend with no title bar ignores it.
//!
//!     handle(*const Self) ?WindowHandle
//!         Native handles a presenting renderer builds a surface from, or null
//!         when this platform has no window to present into.
//!
//! Lifecycle is events and input is a snapshot: closing, resizing and focus
//! arrive as `Event`s, while keys and pointer state are sampled by `poll`.
//!
//! Dispatch must stay comptime; see AGENTS.md invariant 23 and
//! `docs/rendering.md`.
//!
//! # Backends
//!
//!   backends/windows.zig   the Win32 window. Windows only.
//!   backends/headless.zig  no window, no input, a fixed surface size.
//!                          Every target.
//!
//! Thread safety: none. A backend is used from the thread that created it.
const std = @import("std");
const builtin = @import("builtin");

const window = @import("window.zig");
const window_config = @import("window_config.zig");
const input = @import("input.zig");
const events = @import("window_events.zig");

pub const time = @import("time.zig");
pub const Clock = time;

pub const Config = window_config.Config;
pub const Mode = window_config.Mode;
pub const Size = window.Size;

pub const Key = input.Key;
pub const Input = input.Input;
pub const Point = input.Point;
pub const Delta = input.Delta;

pub const Event = events.Event;
pub const EventQueue = events.Queue;

pub const WindowHandle = @import("window_handle.zig").WindowHandle;

/// The null platform: no window, no input, a fixed surface size. Every target.
pub const Headless = @import("backends/headless.zig");

/// The Win32 window. `void` elsewhere, so the engine still builds on other
/// targets; `Headless` is the platform that does exist everywhere.
pub const Window = if (builtin.os.tag == .windows)
    @import("backends/windows.zig")
else
    void;

test "every platform module is referenced, so its tests are in the test binary" {
    _ = window;
    _ = window_config;
    _ = input;
    _ = events;
    _ = time;
    _ = WindowHandle;
    _ = Headless;
    _ = Window;
    _ = std;
}
