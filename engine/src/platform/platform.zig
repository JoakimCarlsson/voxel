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
const builtin = @import("builtin");

const window = @import("window.zig");
const input = @import("input.zig");

pub const Config = window.Config;
pub const Size = window.Size;
pub const Handles = window.Handles;

pub const Key = input.Key;
pub const Input = input.Input;
pub const Point = input.Point;
pub const Delta = input.Delta;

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
    _ = input;
    _ = Headless;
    _ = Window;
}
