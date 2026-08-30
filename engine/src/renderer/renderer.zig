//! The renderer seam: what to draw, how to draw it, and the line between them.
//!
//! # What sits above the line
//!
//! Everything that describes a frame, none of which touches a device:
//!
//!   Scene       the world flattened into the arrays a shader indexes
//!   view        cameras, render settings, and the `View` that pairs them
//!   Layer       the client-resolution debug UI surface, premultiplied
//!
//! All plain data: none of it allocates a device resource or names a Vulkan
//! type.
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
//! all of them, and nothing below it imports `Scene` or `World`.
//!
//! # The interface
//!
//! A renderer backend is a type with these public declarations. `runtime.run`
//! takes the backend as a comptime parameter, so a missing declaration is a
//! compile error at the call site; `assertSatisfiesSeam` names which one.
//!
//! Dispatch must stay comptime; see AGENTS.md invariant 23 and
//! `docs/rendering.md`.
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
//! Each view carries its own camera, settings and resolution, is rendered in
//! submission order, and the last one is what reaches the window. A backend
//! with one render target pays a full pass per view.
//!
//! Thread safety: none, in any backend.
const std = @import("std");

pub const Scene = @import("render_world.zig");
pub const canvas = @import("debug/canvas.zig");
pub const font = @import("debug/font.zig");
pub const ui = @import("debug/ui.zig");
pub const overlay = @import("debug/overlay.zig");
pub const wireframe = @import("debug/wireframe.zig");
pub const bodies = @import("debug/bodies.zig");
pub const Counters = @import("debug/counters.zig");
pub const offscreen = @import("debug/offscreen.zig");
pub const Swapchain = @import("vulkan/swapchain.zig");
pub const Pipelines = @import("vulkan/pipelines.zig");
pub const passes = @import("vulkan/passes.zig");
pub const Layer = @import("debug/layer.zig");
pub const view = @import("camera.zig");

pub const Gpu = @import("vulkan/backend.zig");
pub const Null = @import("vulkan/null.zig");

// -- tests -------------------------------------------------------------------

const testing = std.testing;

/// Fail to compile unless `Backend` declares everything the seam requires,
/// naming the first declaration that is missing.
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
