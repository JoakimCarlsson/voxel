//! voxel-destruction: the game.
//!
//! The public surface of the game module, as `engine/src/root.zig` is the
//! engine's. `tools/bench.zig` imports it for the scenes.
//!
//! This module imports `voxel`; nothing in `voxel` imports this, and the module
//! graph is acyclic, so the reverse is a compile error.
//!
//! # Layout
//!
//!   scenes      the room, and the sweep that severs its front wall
//!   Player      what the keys and the mouse mean, and what shooting does
//!   options     the command line
//!   modes       the interactive run mode
//!
//! Thread safety: none.

pub const scenes = @import("scenes.zig");
pub const Player = @import("Player.zig");
pub const options = @import("options.zig");

pub const modes = struct {
    pub const interactive = @import("modes/interactive.zig");
};

test {
    _ = scenes;
    _ = Player;
    _ = options;
}
