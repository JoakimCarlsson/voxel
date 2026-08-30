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

/// Everything the game can put in the scene that is not a body.
pub const Kind = union(enum) {
    /// The one entity that reads the keyboard. Owns the kinematic body of its
    /// character, and the camera is written from that body's eye.
    player: Player,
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
/// for the order. An entity destroyed here is swept by the following
/// `Store.postStep`. Never allocates.
pub fn update(store: *Store, world: *v.World, dt: f32) void {
    var it = store.iterator();
    while (it.next()) |e| switch (e.ptr.payload) {
        .player => |*p| p.update(world, dt),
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

test "a player entity walks its character and survives the sweep" {
    const gpa = testing.allocator;
    var world = try v.World.init(gpa);
    defer world.deinit();

    const floor = try world.addBody(.static);
    {
        const body = world.get(floor).?;
        _ = try body.fillBox(gpa, v.math.IVec3.init(-30, 0, -30), v.math.IVec3.init(30, 4, 30), v.material.concrete);
        try body.refresh(gpa);
        world.invalidateIndex();
    }
    const top = world.get(floor).?.worldAabb().?.max.y;

    var store = try Store.init(gpa);
    defer store.deinit(gpa);

    const player = store.create(.{ .player = .{} }).?;
    const body = try store.get(player).?.payload.player.spawn(&world, v.math.Vec3.init(0, top, 0));
    try store.attach(gpa, player, body);
    store.get(player).?.payload.player.wish = .{ .move = v.math.Vec3.init(0, 0, 2) };

    const start = store.get(player).?.payload.player.character.?.pos;
    for (0..60) |_| try stepFrame(&store, &world, gpa);

    const walked = store.get(player).?.payload.player.character.?;
    try testing.expect(walked.onGround());
    try testing.expect(walked.pos.z > start.z + 1.0);
    try testing.expectEqual(@as(u32, 1), store.count());
}
