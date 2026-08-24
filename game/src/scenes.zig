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

/// Build the house: a concrete foundation, brick walls with glazed openings, a
/// plaster partition, a boarded floor and ceiling, a pitched wooden roof, a
/// brick chimney, and the porch, path and garden outside.
///
/// One static body, every voxel connected to the foundation, so nothing falls
/// until something is cut away. Everything at or below `wall - 1` is anchored.
/// Returns the new body, refreshed and clean.
///
/// Errors: `error.OutOfMemory`.
pub fn room(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    const gpa = world.gpa;

    body.anchor_below = wall - 1;

    try foundation(gpa, body);
    try exteriorWalls(gpa, body);
    try openings(gpa, body);
    try interior(gpa, body);
    try roof(gpa, body);
    try chimney(gpa, body);
    try porch(gpa, body);

    try body.refresh(gpa);
    body.dirty = false;
    return id;
}

// Openings, in voxels. The door and the windows are cut out of the walls after
// they are built, then the windows are glazed and every head gets a steel
// lintel.

const door_x0 = 20;
const door_x1 = 27;
const door_top = 19;
const window_y0 = 12;
const window_y1 = 21;
const lintel_y0 = 22;
const lintel_y1 = 23;

/// Where the interior partition stands, in voxels: one plaster leaf at this x.
const partition_x = 39;

/// Local lattice height of the boarded floor and of the ceiling below the roof.
const floor_y = wall;
const ceiling_y = 26;

/// Concrete slab under the whole footprint.
fn foundation(gpa: std.mem.Allocator, body: *v.Body) !void {
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, 0, 0), IVec3.init(room_w - 1, wall - 1, room_d - 1), v.material.concrete);
}

/// Four brick walls, `wall` voxels thick, from the slab to the wall head.
fn exteriorWalls(gpa: std.mem.Allocator, body: *v.Body) !void {
    const brick = v.material.brick;
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, wall, 0), IVec3.init(room_w - 1, room_h - 1, wall - 1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, wall, room_d - wall), IVec3.init(room_w - 1, room_h - 1, room_d - 1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(0, wall, 0), IVec3.init(wall - 1, room_h - 1, room_d - 1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(room_w - wall, wall, 0), IVec3.init(room_w - 1, room_h - 1, room_d - 1), brick);
}

/// Cut the doorway and the four windows, glaze the windows, and carry each head
/// on a steel lintel.
fn openings(gpa: std.mem.Allocator, body: *v.Body) !void {
    const air = v.material.air;
    const glass = v.material.glass;
    const steel = v.material.steel;

    _ = try v.edit.fillBox(gpa, body, IVec3.init(door_x0, wall, 0), IVec3.init(door_x1, door_top, wall - 1), air);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(door_x0 - 1, door_top + 1, 0), IVec3.init(door_x1 + 1, door_top + 2, wall - 1), steel);

    for ([_][2]i32{ .{ 4, 12 }, .{ 44, 53 } }) |span| {
        _ = try v.edit.fillBox(gpa, body, IVec3.init(span[0], window_y0, 0), IVec3.init(span[1], window_y1, wall - 1), glass);
        _ = try v.edit.fillBox(gpa, body, IVec3.init(span[0] - 1, lintel_y0, 0), IVec3.init(span[1] + 1, lintel_y1, wall - 1), steel);
    }

    for ([_]i32{ 0, room_w - wall }) |x0| {
        _ = try v.edit.fillBox(gpa, body, IVec3.init(x0, window_y0, 22), IVec3.init(x0 + wall - 1, window_y1, 33), glass);
        _ = try v.edit.fillBox(gpa, body, IVec3.init(x0, lintel_y0, 21), IVec3.init(x0 + wall - 1, lintel_y1, 34), steel);
    }

    _ = try v.edit.fillBox(gpa, body, IVec3.init(20, window_y0, room_d - wall), IVec3.init(39, window_y1, room_d - 1), glass);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(19, lintel_y0, room_d - wall), IVec3.init(40, lintel_y1, room_d - 1), steel);
}

/// Boarded floor, ceiling joists, and the plaster partition between the two
/// rooms, with its own doorway.
///
/// The joists and the partition stop a voxel short of the front and back walls,
/// the way joists bearing on two walls do. `severFrontWall` relies on that:
/// anything butted against the front wall holds the severed strip up.
fn interior(gpa: std.mem.Allocator, body: *v.Body) !void {
    const wood = v.material.wood;
    const lo = wall;
    const hi_x = room_w - wall - 1;
    const hi_z = room_d - wall - 1;

    _ = try v.edit.fillBox(gpa, body, IVec3.init(lo, floor_y, lo), IVec3.init(hi_x, floor_y, hi_z), wood);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(lo, ceiling_y, lo + 1), IVec3.init(hi_x, ceiling_y, hi_z - 1), wood);

    _ = try v.edit.fillBox(gpa, body, IVec3.init(partition_x, floor_y, lo + 1), IVec3.init(partition_x, ceiling_y - 1, hi_z - 1), v.material.plaster);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(partition_x, floor_y + 1, 26), IVec3.init(partition_x, door_top, 33), v.material.air);
}

/// Height of the underside of the roof over row `z`, in voxels.
///
/// The ridge runs along x at the middle of the depth, and the pitch is one voxel
/// of rise per two of run, so the roof meets the wall head at the eaves.
fn roofBase(z: i32) i32 {
    return room_h + @divFloor(@min(z, room_d - 1 - z), 2);
}

/// Two courses of planks over the pitch, and the brick gable that fills the
/// triangle between each end wall and the slope.
fn roof(gpa: std.mem.Allocator, body: *v.Body) !void {
    var z: i32 = 0;
    while (z < room_d) : (z += 1) {
        const y = roofBase(z);
        _ = try v.edit.fillBox(gpa, body, IVec3.init(0, y, z), IVec3.init(room_w - 1, y + 1, z), v.material.wood);
        if (y == room_h) continue;
        _ = try v.edit.fillBox(gpa, body, IVec3.init(0, room_h, z), IVec3.init(wall - 1, y - 1, z), v.material.brick);
        _ = try v.edit.fillBox(gpa, body, IVec3.init(room_w - wall, room_h, z), IVec3.init(room_w - 1, y - 1, z), v.material.brick);
    }
}

/// Brick stack in the corner of the right-hand room, carried through the roof.
fn chimney(gpa: std.mem.Allocator, body: *v.Body) !void {
    _ = try v.edit.fillBox(gpa, body, IVec3.init(52, wall, 6), IVec3.init(57, roofBase(6) + 6, 11), v.material.brick);
}

/// Stone steps with a rubber mat, an asphalt path to the door, an ice patch on
/// it, and a dirt bed beside it.
///
/// All of it sits at or below `wall - 1`, so it is anchored, and all of it
/// touches the foundation, so the house is one connected component.
fn porch(gpa: std.mem.Allocator, body: *v.Body) !void {
    const ground = wall - 1;
    _ = try v.edit.fillBox(gpa, body, IVec3.init(18, 0, -4), IVec3.init(29, ground, -1), v.material.stone);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(door_x0, 0, -20), IVec3.init(door_x1, ground, -5), v.material.asphalt);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(4, 0, -16), IVec3.init(19, ground, -5), v.material.dirt);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(door_x0, wall, -3), IVec3.init(door_x1, wall, -2), v.material.rubber);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(door_x0, wall, -14), IVec3.init(door_x1, wall, -9), v.material.ice);
}

/// Edge length of one crate, in voxels.
pub const crate_side = 4;

/// Stack wooden crates on the dirt bed beside the path, in view of where the
/// player starts.
///
/// One dynamic body per crate, in a 3 x 2 wall two crates deep, so shooting them
/// shows what wood does that concrete does not: a lower friction slides further,
/// a non-zero restitution bounces, and a smaller dust threshold leaves finer
/// debris. Each body is refreshed and clean. Adds nothing to the house body, so
/// `room`'s geometry is unchanged.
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
                    0.6 + @as(f32, @floatFromInt(col)) * size,
                    base + size * (@as(f32, @floatFromInt(row)) + 0.5),
                    -1.4 + @as(f32, @floatFromInt(depth)) * size,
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
/// a vertical cut at each end to separate it from the side walls, and a slot
/// along the wall head to separate it from the roof it carries. Sphere carves,
/// so the break edge is ragged rather than a clean plane.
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

    var head_x: i32 = wall;
    while (head_x <= room_w - wall - 1) : (head_x += 3) {
        const body = world.get(id) orelse break;
        const c = body.voxelCenterWorld(IVec3.init(head_x, room_h - 1, wall / 2));
        out.removed += world.carveSphere(c, cut_radius);
        out.shots += 1;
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

test "the crates settle on the bed beside the path and go to sleep" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    _ = try room(&w);
    try crates(&w);
    try testing.expectEqual(@as(u32, 13), w.bodies.count());

    var last: v.World.Stats = undefined;
    for (0..400) |_| last = try w.step();
    try testing.expectEqual(@as(u32, 0), last.awake);

    const bed_top = config.voxel_size * @as(f32, @floatFromInt(wall));
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind != .dynamic) continue;
        const box = e.ptr.worldAabb().?;
        try testing.expect(box.min.y > bed_top - config.voxel_size);
        try testing.expect(box.max.z < 0);
    }
}

test "every voxel of the house has a material the renderer knows" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    const id = try room(&w);
    var seen = [_]bool{false} ** 256;
    var it = w.get(id).?.grid.solidIterator();
    while (it.next()) |item| seen[item.mat] = true;

    for (seen, 0..) |used, index| {
        if (!used) continue;
        try testing.expect(index < v.material.table.len);
    }
    try testing.expect(seen[v.material.glass]);
    try testing.expect(seen[v.material.brick]);
}
