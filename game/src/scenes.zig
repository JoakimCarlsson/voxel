//! The scenes this game builds.
//!
//! Every run mode and `tools/bench.zig` build them from here, so the benchmark
//! measures the same geometry the game runs.
//!
//! Units: voxels in this module, metres once through `Body.voxelCenterWorld`.
//! At `config.voxel_size` the room is 6 x 3 x 6 m.
//!
//! Allocation: building a scene allocates chunks from the world's pool. Nothing
//! here is called from the frame loop.
//!
//! Thread safety: none.
const std = @import("std");
const v = @import("voxel");

const IVec3 = v.math.IVec3;

/// Room dimensions in voxels.
/// Interior extent of the room along X, in voxels, walls included.
pub const room_w = 60;
/// Height of the walls, in voxels, floor slab included.
pub const room_h = 30;
/// Interior extent along Z, in voxels, walls included.
pub const room_d = 60;
/// Thickness of the floor slab and each wall, in voxels. Must be at least 1;
/// `room` anchors everything below `wall`, so a value of 0 leaves the building
/// unanchored and it collapses on the first step.
pub const wall = 2;

/// Height at which `severFrontWall` cuts, in voxels. Must be above `wall` and
/// below `room_h`, or the sweep cuts through the floor or misses entirely.
pub const cut_y = 22;

/// Build the room: a floor slab and four walls of concrete, one static body,
/// with no ceiling.
///
/// Everything in the floor slab is anchored, so a component that loses its path
/// to the floor falls. Returns the new body, refreshed and clean.
///
/// Errors: `error.OutOfMemory`.
pub fn room(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    const concrete = v.material.concrete;

    // Anything in the floor slab counts as anchored: this is what holds the
    // building up, and whatever loses its path to it falls.
    body.anchor_below = wall - 1;

    const gpa = world.gpa;
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, 0, 0), IVec3.init(room_w - 1, wall - 1, room_d - 1), concrete);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, wall, 0), IVec3.init(wall - 1, room_h - 1, room_d - 1), concrete);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(room_w - wall, wall, 0), IVec3.init(room_w - 1, room_h - 1, room_d - 1), concrete);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(wall, wall, 0), IVec3.init(room_w - wall - 1, room_h - 1, wall - 1), concrete);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(wall, wall, room_d - wall), IVec3.init(room_w - wall - 1, room_h - 1, room_d - 1), concrete);

    try body.refresh(gpa);
    body.dirty = false;
    return id;
}

/// What one sever sweep did.
pub const Sweep = struct {
    /// Voxels removed across every carve.
    removed: u32 = 0,
    /// Carves performed.
    shots: u32 = 0,
};

/// Cut the top of the front wall free: a horizontal slot across it at `cut_y`,
/// then a vertical cut at each end to separate it from the side walls. Sphere
/// carves, so the break edge is ragged rather than a clean plane.
///
///   id: a body built by `room`; anything else carves nothing meaningful
///
/// Returns what was removed. Marks the body dirty and wakes it, but does not
/// step: the caller decides when the collapse runs. Never allocates.
pub fn severFrontWall(world: *v.World, id: v.Body.Id) Sweep {
    var out: Sweep = .{};
    const radius = 0.22; // just over two voxels

    var x: i32 = wall;
    while (x <= room_w - wall - 1) : (x += 3) {
        const body = world.get(id) orelse break;
        const c = body.voxelCenterWorld(IVec3.init(x, cut_y, wall / 2));
        out.removed += world.carveSphere(c, radius);
        out.shots += 1;
    }

    for ([_]i32{ wall, room_w - wall - 1 }) |edge_x| {
        var y: i32 = cut_y;
        while (y <= room_h - 1) : (y += 3) {
            const body = world.get(id) orelse break;
            const c = body.voxelCenterWorld(IVec3.init(edge_x, y, wall / 2));
            out.removed += world.carveSphere(c, radius);
            out.shots += 1;
        }
    }
    return out;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "the room is anchored to its floor and holds together" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    const id = try room(&w);
    const body = w.get(id).?;
    try testing.expectEqual(v.Body.Kind.static, body.kind);
    try testing.expect(body.grid.solid > 0);

    // Nothing has been cut, so a step must not break anything off.
    const stats = try w.step();
    try testing.expectEqual(@as(u32, 0), stats.splits);
    try testing.expectEqual(@as(u32, 1), w.bodies.count());
}

test "severing the front wall drops exactly one fragment" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    const id = try room(&w);
    const sweep = severFrontWall(&w, id);
    try testing.expect(sweep.removed > 0);
    try testing.expect(sweep.shots > 0);

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 1), stats.splits);
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
}
