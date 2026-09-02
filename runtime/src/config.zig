//! What the runtime opens and how it presents.
//!
//! Every field is a property of the window or the device; a camera is the
//! game's data and is asked for per frame instead.
//!
//! Size, mode, decoration and title live on `window`, which is
//! `platform.Config` and carries its own defaults.
//!
//! Thread safety: none.
const std = @import("std");
const engine = @import("engine");

const platform = engine.platform;

pub const Config = struct {
    /// The window to open. See `platform/window_config.zig`.
    window: platform.Config = .{},
    /// Client resolution is divided by this to get the render target. 1 renders
    /// at the client resolution. The overlay cycles it from 1 to 4.
    render_scale: u32 = 1,
    /// Overlay pixel scale, as an upper bound: the overlay lowers it when the
    /// panel would not fit the window. 0 derives one from the window height.
    ui_scale: u32 = 0,
    /// Wait for vertical blank when presenting. Off measures the renderer
    /// rather than the display.
    vsync: bool = true,
    /// Hold the pointer for mouse look while the game has it.
    ///
    /// The loop releases it whenever F1 gives the mouse to the debug UI, the
    /// simulation is paused, or the window loses focus, and tells the game
    /// which state it is in through `Frame.pointer_locked`. A game that wants a
    /// visible cursor leaves this off and reads `Input.mouse` instead.
    pointer_lock: bool = false,
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "the window's defaults come from platform, not from a copy here" {
    const cfg: Config = .{};
    const window: platform.Config = .{};
    try testing.expectEqual(window.width, cfg.window.width);
    try testing.expectEqual(window.height, cfg.window.height);
    try testing.expectEqual(window.mode, cfg.window.mode);
}
