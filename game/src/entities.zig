//! The game's entity kinds, and the store that holds them.
//!
//! The engine's entity layer is generic over a payload type; `Kind` is the
//! game's, and `Store` is the store over it. See
//! `engine/src/simulation/entities.zig` for the lifecycle, the handle rules and the
//! collapse policy.
//!
//! A new kind needs a variant in `Kind` and a case in `update`, the only place
//! that knows which kind does what.
//!
//! Allocation: `Store.init` reserves `config.budget.entities` records. Thread
//! safety: none.
const v = @import("engine");
const runtime = @import("runtime");

const Player = @import("Player.zig");
const Projectile = @import("Projectile.zig");

/// Everything the game can put in the scene that is not a body.
pub const Kind = union(enum) {
    /// The one entity that reads the keyboard. Owns the kinematic body of its
    /// character, and the camera is written from that body's eye.
    player: Player,
    /// A grenade in flight. Owns no body; its position is the entity's.
    projectile: Projectile,
};

/// The game's entity store.
pub const Store = v.Entities(Kind);

/// A handle into `Store`.
pub const Id = Store.Id;

/// Run every entity in `store` for one fixed step, in store order.
///
///   world: entities may carve it and move its bodies; no step is running
///   dt:    the fixed step, `config.dt`
///
/// Call once per fixed step, before `World.step`; see `runtime/runtime.zig`
/// for the order. A projectile that detonates is destroyed, which the following
/// `Store.postStep` sweeps, and a grenade launched here first runs on the next
/// step. Never allocates.
pub fn update(store: *Store, world: *v.World, dt: f32) void {
    var it = store.iterator();
    while (it.next()) |e| switch (e.ptr.payload) {
        .player => |*p| p.update(store, world, dt),
        .projectile => |*p| if (p.step(&e.ptr.pos, world, dt)) store.destroy(e.id),
    };
}

// -- tests -------------------------------------------------------------------

const std = @import("std");
const testing = std.testing;

/// One fixed step in the order `runtime.run` runs it: entity update, the world
/// step, then the entity sweep.
fn stepFrame(store: *Store, world: *v.World, gpa: std.mem.Allocator) !void {
    update(store, world, v.config.dt);
    _ = try world.step();
    store.postStep(gpa, world);
}

test "a grenade the player launched craters the wall it hits and is then swept" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    const wall = try world.addBody(.static);
    {
        const body = world.get(wall).?;
        body.anchor_below = 0;
        _ = try body.fillBox(gpa, v.math.IVec3.init(0, 0, 0), v.math.IVec3.init(19, 19, 1), v.material.concrete);
        try body.refresh(gpa);
    }

    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    const player = store.create(.{ .player = .{} }).?;
    const target = world.get(wall).?.voxelCenterWorld(v.math.IVec3.init(10, 10, 1));
    store.get(player).?.payload.player.launch = .{
        .origin = target.add(v.math.Vec3.init(0, 0, 3)),
        .dir = v.math.Vec3.init(0, 0, -1),
    };

    try stepFrame(&store, &world, gpa);
    try testing.expectEqual(@as(u32, 2), store.count());

    var steps: u32 = 0;
    while (store.count() > 1) : (steps += 1) {
        try testing.expect(steps < 200);
        try stepFrame(&store, &world, gpa);
    }

    try testing.expect(!world.get(wall).?.grid.isSolid(v.math.IVec3.init(10, 10, 1)));
    try testing.expect(store.get(player) != null);
}
