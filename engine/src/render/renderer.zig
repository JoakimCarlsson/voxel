//! The renderer seam: what to draw, how to draw it, and the line between them.
//!
//! # What sits above the line
//!
//! Everything that describes a frame, none of which touches a device:
//!
//!   Scene       the world flattened into the arrays a shader indexes
//!   view        cameras, render settings, and the `View` that pairs them
//!   Layer       the client-resolution debug UI surface, premultiplied
//!   DebugDraw   world-space debug geometry, projected onto a `Layer`
//!
//! These are plain data. A test builds them, a benchmark builds them, and a
//! second renderer would consume them unchanged.
//!
//! # What sits below it
//!
//!   Device      loader, instance, surface, logical device, memory, barriers
//!   Swapchain   presentation and the blit onto the acquired image
//!   Staging     the host-visible arena device-local buffers are copied from
//!   Pipelines   descriptor layouts, sets and the two compute pipelines
//!   passes      recording the raymarch and composite dispatches
//!   Counters    the device counters and timestamps that travel back
//!   offscreen   device image to CPU pixels, and reference-image comparison
//!   Gpu         the frame: uploads, images, submission, presentation
//!
//! Dependencies point downwards only. `Gpu` is the one module that knows about
//! all of them, and nothing below it imports `Scene`, `World` or `DebugDraw`.
//!
//! # The interface
//!
//! A renderer backend is a type with these public declarations. As with the
//! platform seam, dispatch is comptime -- `runtime.run` takes the backend as a
//! comptime parameter -- so a missing method is a compile error rather than a
//! null vtable slot, and the abstraction costs nothing on the Vulkan path.
//!
//!     const Error = ...
//!         Error set every method below may return.
//!
//!     const Options = struct { surface, counters, vsync, ... }
//!         Backend-specific, built by `runtime.run` from the platform's
//!         `handles()` and its own `Config`.
//!
//!     const Frame = struct { presented: bool }
//!         Result of one `draw`.
//!
//!     open(std.mem.Allocator, Options) Error!Self
//!     close(*Self) void
//!
//!     deviceName(*const Self) []const u8
//!         For a startup log line.
//!
//!     draw(*Self, *Scene, views: []const view.View, ?*const Layer) Error!Frame
//!         Render every view in order and present the last. `views` must not be
//!         empty. The overlay, when given, must match the client resolution or
//!         it is ignored.
//!
//!     finish(*Self) void
//!         Wait for the last submitted frame and harvest its readbacks.
//!
//!     describeError(anyerror, []u8) []const u8
//!         A message naming what failed, for a user.
//!
//! # Backends
//!
//!   Gpu.zig   the Vulkan renderer. Presents when given a surface, renders
//!             offscreen when not.
//!   Null.zig  accepts submissions and discards them. Every target, no driver.
//!
//! # Several views
//!
//! `draw` takes a slice because a camera is data the game owns and a game may
//! own more than one. Each view carries its own resolution and settings, is
//! rendered in submission order, and the last one is what reaches the window.
//! A backend with one render target therefore pays a full pass per view; a game
//! that wants two views on screen at once needs a target per view, which no
//! backend here has.
//!
//! Thread safety: none, in any backend.
const std = @import("std");

pub const Scene = @import("Scene.zig");
pub const Layer = @import("Layer.zig");
pub const DebugDraw = @import("DebugDraw.zig");
pub const view = @import("view.zig");

pub const Gpu = @import("Gpu.zig");
pub const Null = @import("Null.zig");

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// Compile-time check that `Backend` has everything the seam requires.
///
/// A backend missing a declaration fails here with the name of what is missing,
/// rather than deep inside `runtime.run` at its first call site.
pub fn assertSatisfiesSeam(comptime Backend: type) void {
    for ([_][]const u8{ "Error", "Options", "Frame" }) |decl| {
        if (!@hasDecl(Backend, decl)) {
            @compileError(@typeName(Backend) ++ " is not a renderer: no " ++ decl);
        }
    }
    for ([_][]const u8{ "open", "close", "deviceName", "draw", "finish", "describeError" }) |decl| {
        if (!@hasDecl(Backend, decl)) {
            @compileError(@typeName(Backend) ++ " is not a renderer: no " ++ decl);
        }
    }
}

test "both backends satisfy the seam" {
    comptime assertSatisfiesSeam(Gpu);
    comptime assertSatisfiesSeam(Null);
}
