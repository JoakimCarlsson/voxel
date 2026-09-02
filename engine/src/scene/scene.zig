//! Authored scene runtime over the destructible simulation.
//!
//! `SceneWorld(Payload)` owns object identity, hierarchy and prefab instances.
//! It owns a `SimWorld`, but the simulator remains responsible for bodies,
//! contacts, collapse, debris and queries.
//!
//! Thread safety: none.
const std = @import("std");

pub const body_link = @import("body_link.zig");
pub const object = @import("object.zig");
pub const world = @import("world.zig");
pub const instantiate = @import("instantiate.zig");
pub const entities = @import("entities.zig");

pub const SceneWorld = world.SceneWorld;
pub const BodyLostPolicy = body_link.BodyLostPolicy;
pub const BodyLink = body_link.BodyLink;
pub const VoxelBody = body_link.VoxelBody;
pub const Entities = entities.Entities;

test "every scene module is referenced, so its tests are in the test binary" {
    _ = body_link;
    _ = object;
    _ = world;
    _ = instantiate;
    _ = entities;
    _ = std;
}
