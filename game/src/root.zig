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
//!   yard        the demo map: a brick tower on a canal quay
//!   scenes      the room and the tree, which the bench still measures
//!   entities    the game's entity kinds, over the engine's entity layer
//!   Player      what the keys and the mouse mean, and what shooting does
//!   Projectile  a grenade in flight, and the crater it leaves
//!   options     the command line
//!   modes       the interactive run mode
//!
//! Thread safety: none.

pub const scenes = @import("scenes.zig");
pub const yard = @import("yard.zig");
pub const entities = @import("entities.zig");
pub const Player = @import("Player.zig");
pub const Projectile = @import("Projectile.zig");
pub const options = @import("options.zig");

pub const modes = struct {
    pub const interactive = @import("modes/interactive.zig");
};

test {
    _ = scenes;
    _ = yard;
    _ = entities;
    _ = Player;
    _ = Projectile;
    _ = options;
}
