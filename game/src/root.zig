//! voxel-destruction: the game.
//!
//! The public surface of the game module, as `engine/engine.zig` is the
//! engine's.
//!
//! This module imports `voxel`; nothing in `voxel` imports this, and the module
//! graph is acyclic, so the reverse is a compile error.
//!
//! # Layout
//!
//!   scenes      the room, the tower beside it, and the sweeps that bring
//!               either one down
//!   entities    the game's entity kinds, over the engine's entity layer
//!   Player      what the keys and the mouse mean, and what shooting does
//!   options     the command line
//!   modes       the interactive run mode
//!
//! Thread safety: none.

pub const scenes = @import("scenes.zig");
pub const entities = @import("entities.zig");
pub const asset_export = @import("asset_export.zig");
pub const Player = @import("Player.zig");
pub const options = @import("options.zig");

pub const modes = struct {
    pub const interactive = @import("modes/interactive.zig");
};

test {
    _ = scenes;
    _ = entities;
    _ = asset_export;
    _ = Player;
    _ = options;
    _ = modes;
}
