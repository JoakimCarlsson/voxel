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

const config = v.config;

const IVec3 = v.math.IVec3;
const Vec3 = v.math.Vec3;

/// Extent of the room along X, in voxels, walls included.
pub const room_w = 60;
/// Height of the walls, in voxels, floor slab included.
pub const room_h = 30;
/// Extent of the room along Z, in voxels, walls included.
pub const room_d = 60;
/// Thickness of the floor slab and each wall, in voxels. Must be at least 1;
/// `room` anchors everything below `wall`, so a value of 0 leaves the building
/// unanchored and it collapses on the first step.
pub const wall = 2;

/// Radius of each `severFrontWall` carve, in metres: just over two voxels at
/// `config.voxel_size`.
pub const cut_radius = 0.22;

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

/// Edge length of one crate, in voxels.
pub const crate_side = 4;

/// Stack wooden crates against the back wall of a room built by `room`.
///
/// One dynamic body per crate, resting on the floor slab in a 3 x 2 wall two
/// crates deep, so shooting them shows what wood does that concrete does not:
/// a lower friction slides further, a non-zero restitution bounces, and a
/// smaller dust threshold leaves finer debris. Each body is refreshed and
/// clean. Adds nothing to the room body, so `room`'s geometry is unchanged.
///
/// Errors: `error.OutOfMemory`.
pub fn crates(world: *v.World) !void {
    const gpa = world.gpa;
    const size = config.voxel_size * @as(f32, @floatFromInt(crate_side));
    const base = config.voxel_size * @as(f32, @floatFromInt(wall));

    var col: i32 = 0;
    while (col < 3) : (col += 1) {
        var row: i32 = 0;
        while (row < 2) : (row += 1) {
            var depth: i32 = 0;
            while (depth < 2) : (depth += 1) {
                const id = try world.addBody(.dynamic);
                const body = world.get(id).?;
                _ = try v.edit.fillBox(
                    gpa,
                    body,
                    IVec3.zero,
                    IVec3.init(crate_side - 1, crate_side - 1, crate_side - 1),
                    v.material.wood,
                );
                try body.refresh(gpa);
                body.pos = Vec3.init(
                    1.4 + @as(f32, @floatFromInt(col)) * size,
                    base + size * (@as(f32, @floatFromInt(row)) + 0.5),
                    0.6 + @as(f32, @floatFromInt(depth)) * size,
                );
                body.dirty = false;
            }
        }
    }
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

    var x: i32 = wall;
    while (x <= room_w - wall - 1) : (x += 3) {
        const body = world.get(id) orelse break;
        const c = body.voxelCenterWorld(IVec3.init(x, cut_y, wall / 2));
        out.removed += world.carveSphere(c, cut_radius);
        out.shots += 1;
    }

    for ([_]i32{ wall, room_w - wall - 1 }) |edge_x| {
        var y: i32 = cut_y;
        while (y <= room_h - 1) : (y += 3) {
            const body = world.get(id) orelse break;
            const c = body.voxelCenterWorld(IVec3.init(edge_x, y, wall / 2));
            out.removed += world.carveSphere(c, cut_radius);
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

test "the crates settle on the floor without leaving the room" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    _ = try room(&w);
    try crates(&w);
    const count = w.bodies.count();
    try testing.expectEqual(@as(u32, 13), count);

    var last: v.World.Stats = undefined;
    for (0..400) |_| last = try w.step();
    try testing.expectEqual(@as(u32, 0), last.awake);

    const inside_x = config.voxel_size * @as(f32, @floatFromInt(room_w - wall));
    const inside_z = config.voxel_size * @as(f32, @floatFromInt(room_d - wall));
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind != .dynamic) continue;
        const box = e.ptr.worldAabb().?;
        try testing.expect(box.min.y > 0);
        try testing.expect(box.min.x > 0 and box.max.x < inside_x);
        try testing.expect(box.min.z > 0 and box.max.z < inside_z);
    }
}

