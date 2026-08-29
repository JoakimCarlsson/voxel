//! What window to open.
//!
//! Sizes are a request in physical pixels; `surfaceSize` reports what was
//! granted.
//!
//! Thread safety: none.
const std = @import("std");

/// How the window sits on the desktop.
pub const Mode = enum {
    /// A normal window of the requested client size.
    windowed,
    /// Undecorated and filling the monitor it opens on, so the client area is
    /// the whole screen and `width` and `height` are ignored.
    borderless,
};

pub const Config = struct {
    title: [:0]const u8 = "voxel",
    /// Requested *client* size in pixels: what `surfaceSize` reports and what
    /// the renderer draws into. A decorated backend grows the outer window to
    /// fit its border and caption around this.
    ///
    /// Ignored when `mode` is `.borderless`.
    width: u32 = 1920,
    height: u32 = 1080,
    mode: Mode = .windowed,
    /// Whether the user may resize the window. Ignored when undecorated.
    resizable: bool = true,
    /// Whether the window has a border and caption. False gives the same bare
    /// client area as `.borderless` at the requested size rather than the
    /// screen's.
    decorated: bool = true,
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "the default config asks for a decorated resizable 1920x1080 client area" {
    const cfg: Config = .{};
    try testing.expectEqual(Mode.windowed, cfg.mode);
    try testing.expectEqual(@as(u32, 1920), cfg.width);
    try testing.expectEqual(@as(u32, 1080), cfg.height);
    try testing.expect(cfg.resizable);
    try testing.expect(cfg.decorated);
}
