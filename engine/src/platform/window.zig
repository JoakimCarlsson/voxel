//! What a window is, in the neutral types every backend speaks.
//!
//! `platform` is L1: it owns the OS window and never mentions Vulkan. A
//! presenting renderer is handed `Handles` and builds its own surface from
//! them; see `renderer/vulkan/surface.zig` and AGENTS.md invariant 24.
//!
//! Thread safety: none. A backend is used from the thread that created it.
const std = @import("std");

/// What to open. Everything here is a property of the window itself.
pub const Config = struct {
    title: [:0]const u8 = "voxel",
    /// Initial *client* size in pixels: what `surfaceSize` reports and what the
    /// renderer draws into. A backend with a border and caption grows the outer
    /// window to fit it around this.
    width: u32 = 1920,
    height: u32 = 1080,
};
/// Client area size in pixels.
pub const Size = struct { w: u32, h: u32 };
/// Native handles a renderer creates a presentation surface from.
///
/// Win32 only: a backend on another windowing system cannot fill these.
pub const Handles = struct {
    hinstance: *anyopaque,
    hwnd: *anyopaque,
};
