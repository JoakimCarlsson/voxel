//! The scenes this game builds.
//!
//! Every run mode builds them from here, so each measures the same geometry.
//!
//! Units: voxels in this module, metres once through `Body.voxelCenterWorld`.
//! At `config.voxel_size` the room is 7.2 x 3.6 x 7.2 m and the tower is 8 m tall.
//!
//! Allocation: building a scene allocates chunks from the world's pool. Nothing
//! here is called from the frame loop.
//!
//! Thread safety: none.
const std = @import("std");
const v = @import("engine");
const runtime = @import("runtime");

const config = v.config;

const IVec3 = v.math.IVec3;
const Vec3 = v.math.Vec3;

/// Extent of the room along X, in voxels, walls included.
pub const room_w = 72;
/// Height of the walls, in voxels, floor slab included.
pub const room_h = 36;
/// Extent of the room along Z, in voxels, walls included.
pub const room_d = 72;
/// Thickness of the floor slab and each wall, in voxels. Must be at least 1;
/// `room` anchors everything below `wall`, so a value of 0 leaves the building
/// unanchored and it collapses on the first step.
pub const wall = 2;

/// Radius of each `severFrontWall` carve, in metres: just over two voxels at
/// `config.voxel_size`.
pub const cut_radius = 0.22;

/// Height at which `severFrontWall` cuts, in voxels. Must be above `wall` and
/// below `room_h`, or the sweep cuts through the floor or misses entirely.
pub const cut_y = 27;

/// Build the house: a concrete foundation, brick walls with glazed openings, a
/// plaster partition, a boarded floor and ceiling, a pitched wooden roof, a
/// brick chimney, copper rainwater goods, a cloth awning, and the porch, path,
/// lawn and garden outside.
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
    try rainwater(gpa, body);
    try awning(gpa, body);
    try porch(gpa, body);
    try lawn(gpa, body);

    try body.refresh(gpa);
    body.dirty = false;
    return id;
}

// Openings, in voxels. The door and the windows are cut out of the walls after
// they are built, then the windows are glazed and every head gets a steel
// lintel.

const door_x0 = 24;
const door_x1 = 32;
const door_top = 23;
const window_y0 = 14;
const window_y1 = 26;
const lintel_y0 = 27;
const lintel_y1 = 28;

/// Where the interior partition stands, in voxels: one plaster leaf at this x.
const partition_x = 47;

/// Local lattice height of the boarded floor and of the ceiling below the roof.
const floor_y = wall;
const ceiling_y = 32;

/// Concrete slab under the whole footprint.
fn foundation(gpa: std.mem.Allocator, body: *v.Body) !void {
    _ = try body.fillBox(gpa, IVec3.init(0, 0, 0), IVec3.init(room_w - 1, wall - 1, room_d - 1), v.material.concrete);
}

/// Four brick walls, `wall` voxels thick, from the slab to the wall head.
fn exteriorWalls(gpa: std.mem.Allocator, body: *v.Body) !void {
    const brick = v.material.brick;
    _ = try body.fillBox(gpa, IVec3.init(0, wall, 0), IVec3.init(room_w - 1, room_h - 1, wall - 1), brick);
    _ = try body.fillBox(gpa, IVec3.init(0, wall, room_d - wall), IVec3.init(room_w - 1, room_h - 1, room_d - 1), brick);
    _ = try body.fillBox(gpa, IVec3.init(0, wall, 0), IVec3.init(wall - 1, room_h - 1, room_d - 1), brick);
    _ = try body.fillBox(gpa, IVec3.init(room_w - wall, wall, 0), IVec3.init(room_w - 1, room_h - 1, room_d - 1), brick);
}

/// Cut the doorway and the four windows, glaze the windows, and carry each head
/// on a steel lintel.
fn openings(gpa: std.mem.Allocator, body: *v.Body) !void {
    const air = v.material.air;
    const glass = v.material.glass;
    const steel = v.material.steel;

    _ = try body.fillBox(gpa, IVec3.init(door_x0, wall, 0), IVec3.init(door_x1, door_top, wall - 1), air);
    _ = try body.fillBox(gpa, IVec3.init(door_x0 - 1, door_top + 1, 0), IVec3.init(door_x1 + 1, door_top + 2, wall - 1), steel);

    for ([_][2]i32{ .{ 5, 15 }, .{ 54, 65 } }) |span| {
        _ = try body.fillBox(gpa, IVec3.init(span[0], window_y0, 0), IVec3.init(span[1], window_y1, wall - 1), glass);
        _ = try body.fillBox(gpa, IVec3.init(span[0] - 1, lintel_y0, 0), IVec3.init(span[1] + 1, lintel_y1, wall - 1), steel);
    }

    for ([_]i32{ 0, room_w - wall }) |x0| {
        _ = try body.fillBox(gpa, IVec3.init(x0, window_y0, 26), IVec3.init(x0 + wall - 1, window_y1, 41), glass);
        _ = try body.fillBox(gpa, IVec3.init(x0, lintel_y0, 25), IVec3.init(x0 + wall - 1, lintel_y1, 42), steel);
    }

    _ = try body.fillBox(gpa, IVec3.init(24, window_y0, room_d - wall), IVec3.init(47, window_y1, room_d - 1), glass);
    _ = try body.fillBox(gpa, IVec3.init(23, lintel_y0, room_d - wall), IVec3.init(48, lintel_y1, room_d - 1), steel);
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

    _ = try body.fillBox(gpa, IVec3.init(lo, floor_y, lo), IVec3.init(hi_x, floor_y, hi_z), wood);
    _ = try body.fillBox(gpa, IVec3.init(lo, ceiling_y, lo + 1), IVec3.init(hi_x, ceiling_y, hi_z - 1), wood);

    _ = try body.fillBox(gpa, IVec3.init(partition_x, floor_y, lo + 1), IVec3.init(partition_x, ceiling_y - 1, hi_z - 1), v.material.plaster);
    _ = try body.fillBox(gpa, IVec3.init(partition_x, floor_y + 1, 31), IVec3.init(partition_x, door_top, 40), v.material.air);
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
        _ = try body.fillBox(gpa, IVec3.init(0, y, z), IVec3.init(room_w - 1, y + 1, z), v.material.wood);
        if (y == room_h) continue;
        _ = try body.fillBox(gpa, IVec3.init(0, room_h, z), IVec3.init(wall - 1, y - 1, z), v.material.brick);
        _ = try body.fillBox(gpa, IVec3.init(room_w - wall, room_h, z), IVec3.init(room_w - 1, y - 1, z), v.material.brick);
    }
}

/// Brick stack in the corner of the right-hand room, carried through the roof.
fn chimney(gpa: std.mem.Allocator, body: *v.Body) !void {
    _ = try body.fillBox(gpa, IVec3.init(62, wall, 7), IVec3.init(68, roofBase(7) + 7, 13), v.material.brick);
}

/// Stone steps with a rubber mat, an asphalt path to the door, an ice patch on
/// it, and a dirt bed beside it.
///
/// All of it sits at or below `wall - 1`, so it is anchored, and all of it
/// touches the foundation, so the house is one connected component.
fn porch(gpa: std.mem.Allocator, body: *v.Body) !void {
    const ground = wall - 1;
    _ = try body.fillBox(gpa, IVec3.init(22, 0, -5), IVec3.init(34, ground, -1), v.material.stone);
    _ = try body.fillBox(gpa, IVec3.init(door_x0, 0, -20), IVec3.init(door_x1, ground, -5), v.material.asphalt);
    _ = try body.fillBox(gpa, IVec3.init(5, 0, -16), IVec3.init(23, ground, -5), v.material.dirt);
    _ = try body.fillBox(gpa, IVec3.init(door_x0, wall, -3), IVec3.init(door_x1, wall, -2), v.material.rubber);
    _ = try body.fillBox(gpa, IVec3.init(door_x0, wall, -14), IVec3.init(door_x1, wall, -9), v.material.ice);
}

/// Height of the eaves gutter above the lattice floor, in voxels: one course
/// below the wall head, so it sits under the roof edge.
const gutter_y = room_h - 1;

/// Copper gutter along both eaves, a downpipe off the near corner, and the
/// plastic water butt under it.
///
/// Every piece stands clear of the walls in z and shares a face with the wall or
/// the lawn, which is what keeps the house one component.
fn rainwater(gpa: std.mem.Allocator, body: *v.Body) !void {
    const copper = v.material.copper;
    for ([_]i32{ -1, room_d }) |z| {
        _ = try body.fillBox(gpa, IVec3.init(-1, gutter_y, z), IVec3.init(room_w, gutter_y, z), copper);
    }
    _ = try body.fillBox(gpa, IVec3.init(room_w, 12, room_d - 1), IVec3.init(room_w, gutter_y, room_d), copper);
    _ = try body.fillBox(gpa, IVec3.init(room_w - 2, wall, room_d + 1), IVec3.init(room_w + 3, wall + 9, room_d + 6), v.material.plastic);
}

/// Cloth awning over the wide rear window, on two steel struts.
fn awning(gpa: std.mem.Allocator, body: *v.Body) !void {
    const out = room_d + 4;
    for ([_]i32{ 23, 48 }) |x| {
        _ = try body.fillBox(gpa, IVec3.init(x, 22, room_d), IVec3.init(x, 22, out), v.material.steel);
    }
    _ = try body.fillBox(gpa, IVec3.init(23, 23, room_d), IVec3.init(48, 23, out), v.material.cloth);
}

/// Depth of the lawn behind the house, in voxels.
const lawn_d = 20;

/// Grass behind the house with a sand pit cut into it and a leafy hedge along
/// its far edge.
///
/// Sits at or below `wall - 1` like the rest of the ground, so it is anchored,
/// and butts against the rear wall, so it is part of the same component.
fn lawn(gpa: std.mem.Allocator, body: *v.Body) !void {
    const ground = wall - 1;
    const far = room_d + lawn_d - 1;
    const right = room_w + 20;
    _ = try body.fillBox(gpa, IVec3.init(0, 0, room_d), IVec3.init(right, ground, far), v.material.grass);
    _ = try body.fillBox(gpa, IVec3.init(8, 0, room_d + 4), IVec3.init(21, ground, room_d + 13), v.material.sand);
    _ = try body.fillBox(gpa, IVec3.init(40, wall, far - 1), IVec3.init(right, wall + 5, far), v.material.leaves);
    _ = try body.fillBox(gpa, IVec3.init(right, 0, room_d), IVec3.init(right, wall, far), v.material.stone);
    _ = try body.fillBox(gpa, IVec3.init(0, 0, far), IVec3.init(39, wall, far), v.material.stone);
}

/// Where the tree's trunk stands, in the same voxel lattice as the house.
///
/// Clear of the house in x by more than the canopy's radius, so the two bodies
/// never overlap.
const trunk_x = room_w + 17;
const trunk_z = room_d + 8;

/// Height of the trunk above the lawn, in voxels.
const trunk_h = 26;

/// How far the canopy's outer voxels may bulge past its lobes, as a fraction of
/// a lobe's radius.
const canopy_ragged = 0.20;

/// One rounded mass of leaves: an axis-aligned ellipsoid in voxels.
const Lobe = struct { center: IVec3, radius: IVec3 };

/// The canopy, as four overlapping lobes around the top of the trunk.
///
/// Every lobe must overlap the first, and the first must swallow the trunk head,
/// or the canopy is not one component with the trunk.
const canopy = [_]Lobe{
    .{ .center = IVec3.init(trunk_x, wall + trunk_h + 7, trunk_z), .radius = IVec3.init(13, 10, 13) },
    .{ .center = IVec3.init(trunk_x - 7, wall + trunk_h + 2, trunk_z + 5), .radius = IVec3.init(8, 7, 8) },
    .{ .center = IVec3.init(trunk_x + 6, wall + trunk_h + 4, trunk_z - 6), .radius = IVec3.init(9, 8, 7) },
    .{ .center = IVec3.init(trunk_x + 2, wall + trunk_h + 12, trunk_z + 4), .radius = IVec3.init(7, 6, 7) },
};

/// Voxels of slack around the lobes: the fringe reaches past a lobe's surface,
/// and `leafAt` looks one voxel further still.
const canopy_margin = 4;

/// Inclusive box holding every voxel `leafAt` can return true for.
const canopy_box = blk: {
    var lo = IVec3.init(std.math.maxInt(i32), std.math.maxInt(i32), std.math.maxInt(i32));
    var hi = IVec3.init(std.math.minInt(i32), std.math.minInt(i32), std.math.minInt(i32));
    for (canopy) |lobe| {
        lo = IVec3.init(
            @min(lo.x, lobe.center.x - lobe.radius.x - canopy_margin),
            @min(lo.y, lobe.center.y - lobe.radius.y - canopy_margin),
            @min(lo.z, lobe.center.z - lobe.radius.z - canopy_margin),
        );
        hi = IVec3.init(
            @max(hi.x, lobe.center.x + lobe.radius.x + canopy_margin),
            @max(hi.y, lobe.center.y + lobe.radius.y + canopy_margin),
            @max(hi.z, lobe.center.z + lobe.radius.z + canopy_margin),
        );
    }
    break :blk .{ .lo = lo, .hi = hi };
};

/// Deterministic value in [0, 1] for one voxel. Not an RNG: the same coordinate
/// gives the same value in every run, so the scene is reproducible.
fn jitter(p: IVec3) f32 {
    const h = std.hash.Wyhash.hash(0x5eed, std.mem.asBytes(&[3]i32{ p.x, p.y, p.z }));
    return @as(f32, @floatFromInt(h & 0xffff)) / 65535.0;
}

/// How far `p` lies from `lobe`'s centre, as a fraction of its radius on each
/// axis. 1 is the surface.
fn lobeDepth(lobe: Lobe, p: IVec3) f32 {
    var sum: f32 = 0;
    for ([_][2]i32{
        .{ p.x - lobe.center.x, lobe.radius.x },
        .{ p.y - lobe.center.y, lobe.radius.y },
        .{ p.z - lobe.center.z, lobe.radius.z },
    }) |axis| {
        const t = @as(f32, @floatFromInt(axis[0])) / @as(f32, @floatFromInt(axis[1]));
        sum += t * t;
    }
    return sum;
}

/// Whether `p` is inside any lobe outright.
fn inCanopy(p: IVec3) bool {
    for (canopy) |lobe| {
        if (lobeDepth(lobe, p) <= 1.0) return true;
    }
    return false;
}

/// Whether `p` is one of the voxels bulging past a lobe's surface.
fn onFringe(p: IVec3) bool {
    for (canopy) |lobe| {
        if (lobeDepth(lobe, p) <= 1.0 + jitter(p) * canopy_ragged) return true;
    }
    return false;
}

/// Whether `p` should hold a leaf.
///
/// A fringe voxel is kept only where it shares a face with a voxel inside a lobe,
/// which is what keeps the ragged edge from stranding leaves no lobe connects
/// to.
fn leafAt(p: IVec3) bool {
    if (inCanopy(p)) return true;
    if (!onFringe(p)) return false;
    for ([_]IVec3{
        IVec3.init(1, 0, 0), IVec3.init(-1, 0, 0),
        IVec3.init(0, 1, 0), IVec3.init(0, -1, 0),
        IVec3.init(0, 0, 1), IVec3.init(0, 0, -1),
    }) |step| {
        if (inCanopy(p.add(step))) return true;
    }
    return false;
}

/// Plant the tree on the lawn: a wooden trunk with four branches, under a
/// canopy of leaves.
///
/// One static body of its own, anchored at the trunk foot, so cutting the trunk
/// drops the whole crown as a single fragment. Built in the same lattice as the
/// house and left at the default transform, which is what puts it where the
/// lawn is. Refreshed and clean on return.
///
/// Errors: `error.OutOfMemory`.
pub fn tree(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    const gpa = world.gpa;

    body.anchor_below = wall;

    try crown(gpa, body);
    try branches(gpa, body);
    try trunk(gpa, body);

    try body.refresh(gpa);
    body.dirty = false;
    return id;
}

/// The trunk: three voxels square, on a foot that flares two voxels wider where
/// it meets the lawn.
fn trunk(gpa: std.mem.Allocator, body: *v.Body) !void {
    const wood = v.material.wood;
    _ = try body.fillBox(
        gpa,
        IVec3.init(trunk_x - 2, wall, trunk_z - 2),
        IVec3.init(trunk_x + 2, wall + 1, trunk_z + 2),
        wood,
    );
    _ = try body.fillBox(
        gpa,
        IVec3.init(trunk_x - 1, wall, trunk_z - 1),
        IVec3.init(trunk_x + 1, wall + trunk_h - 1, trunk_z + 1),
        wood,
    );
}

/// Draw a face-connected run of wood from `from` to `to`.
///
/// Each step spans the whole box from the previous voxel to this one, so the run
/// is face-connected the whole way: corner contact holds no component together.
///
/// Errors: `error.OutOfMemory`.
fn limb(gpa: std.mem.Allocator, body: *v.Body, from: IVec3, to: IVec3) !void {
    const span = IVec3.init(to.x - from.x, to.y - from.y, to.z - from.z);
    const steps: i32 = @intCast(@max(@max(@abs(span.x), @abs(span.y)), @abs(span.z)));
    if (steps == 0) {
        _ = try body.fillBox(gpa, from, from, v.material.wood);
        return;
    }

    var prev = from;
    var i: i32 = 1;
    while (i <= steps) : (i += 1) {
        const p = IVec3.init(
            from.x + @divFloor(span.x * i, steps),
            from.y + @divFloor(span.y * i, steps),
            from.z + @divFloor(span.z * i, steps),
        );
        _ = try body.fillBox(
            gpa,
            IVec3.init(@min(prev.x, p.x), @min(prev.y, p.y), @min(prev.z, p.z)),
            IVec3.init(@max(prev.x, p.x), @max(prev.y, p.y), @max(prev.z, p.z)),
            v.material.wood,
        );
        prev = p;
    }
}

/// Where the trunk stops and the crown begins, in voxels.
const crown_base = wall + trunk_h - 5;

/// The branch skeleton, as runs from one voxel to another in the canopy.
///
/// Two tiers off the trunk head plus a leader up the middle, laid out so no leaf
/// of `canopy` is further from wood than `leaves`' `cohesion.span`. That is not
/// decoration: the cohesion pass sheds foliage that reaches further than its
/// material can carry itself, so a canopy without twigs through it drops its
/// outer fifth on the first relabel. `test "every leaf is close enough to wood
/// to hold"` is what keeps the two in step.
const skeleton = blk: {
    const head = IVec3.init(trunk_x, crown_base, trunk_z);
    var runs: [45][2]IVec3 = undefined;
    var n = 0;

    const leader = IVec3.init(trunk_x + 2, crown_base + 19, trunk_z + 4);
    runs[n] = .{ head, leader };
    n += 1;

    for ([_][2]i32{ .{ 1, 0 }, .{ -1, 0 }, .{ 0, 1 }, .{ 0, -1 } }) |dir| {
        const fork = IVec3.init(leader.x, crown_base + 13, leader.z);
        runs[n] = .{ fork, IVec3.init(fork.x + dir[0] * 11, fork.y + 1, fork.z + dir[1] * 11) };
        n += 1;
    }

    for ([_][2]i32{ .{ 1, 1 }, .{ 1, -1 }, .{ -1, 1 }, .{ -1, -1 } }) |dir| {
        const fork = IVec3.init(leader.x, crown_base + 14, leader.z);
        runs[n] = .{ fork, IVec3.init(fork.x + dir[0] * 9, fork.y + 3, fork.z + dir[1] * 9) };
        n += 1;
        runs[n] = .{ leader, IVec3.init(leader.x + dir[0] * 5, leader.y + 2, leader.z + dir[1] * 5) };
        n += 1;
    }

    for ([_][2]i32{ .{ 1, 1 }, .{ 1, -1 }, .{ -1, 1 }, .{ -1, -1 } }) |dir| {
        const tip = IVec3.init(trunk_x + dir[0] * 8, crown_base + 8, trunk_z + dir[1] * 8);
        runs[n] = .{ head, tip };
        n += 1;
        runs[n] = .{ tip, IVec3.init(tip.x + dir[0] * 6, tip.y + 6, tip.z + dir[1] * 4) };
        n += 1;
        runs[n] = .{ tip, IVec3.init(tip.x + dir[0] * 4, tip.y - 5, tip.z + dir[1] * 6) };
        n += 1;
        runs[n] = .{ tip, IVec3.init(tip.x + dir[0] * 2, tip.y + 11, tip.z + dir[1] * 2) };
        n += 1;
    }
    for ([_][2]i32{ .{ 1, 0 }, .{ -1, 0 }, .{ 0, 1 }, .{ 0, -1 } }) |dir| {
        const tip = IVec3.init(trunk_x + dir[0] * 10, crown_base + 7, trunk_z + dir[1] * 10);
        runs[n] = .{ head, tip };
        n += 1;
        runs[n] = .{ tip, IVec3.init(tip.x + dir[0] * 5, tip.y + 5, tip.z + dir[1] * 5) };
        n += 1;
        runs[n] = .{ tip, IVec3.init(tip.x + dir[0] * 4, tip.y - 4, tip.z + dir[1] * 4) };
        n += 1;
    }
    break :blk runs[0..n].*;
};

/// The branch skeleton, drawn as wood.
fn branches(gpa: std.mem.Allocator, body: *v.Body) !void {
    for (skeleton) |run| try limb(gpa, body, run[0], run[1]);
}

/// Every leaf voxel of the canopy.
///
/// Complexity: one test per voxel of the canopy's bounding box, a few tens of
/// thousands. Setup only.
fn crown(gpa: std.mem.Allocator, body: *v.Body) !void {
    var y = canopy_box.lo.y;
    while (y <= canopy_box.hi.y) : (y += 1) {
        var z = canopy_box.lo.z;
        while (z <= canopy_box.hi.z) : (z += 1) {
            var x = canopy_box.lo.x;
            while (x <= canopy_box.hi.x) : (x += 1) {
                const p = IVec3.init(x, y, z);
                if (leafAt(p)) _ = try body.fillBox(gpa, p, p, v.material.leaves);
            }
        }
    }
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
                _ = try body.fillBox(
                    gpa,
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

// -- material wall range -----------------------------------------------------

/// Every solid material in table order, for scene fixtures that need one body
/// per material while keeping material indices append-only.
pub const wall_materials = [_]u8{
    v.material.concrete,
    v.material.wood,
    v.material.stone,
    v.material.brick,
    v.material.glass,
    v.material.steel,
    v.material.ice,
    v.material.dirt,
    v.material.plaster,
    v.material.rubber,
    v.material.asphalt,
    v.material.leaves,
    v.material.grass,
    v.material.sand,
    v.material.copper,
    v.material.plastic,
    v.material.cloth,
};

/// Width of one material test wall, in voxels.
pub const material_wall_w = 12;
/// Height of one material test wall, in voxels.
pub const material_wall_h = 240;
/// Thickness of one material test wall, in voxels.
pub const material_wall_d = 2;
/// Highest anchored course of one material test wall, in voxels.
pub const material_wall_anchor_y = 1;
/// Gap between material test walls, in metres.
pub const material_wall_gap = 0.4;

const material_wall_stride = config.voxel_size * @as(f32, @floatFromInt(material_wall_w)) + material_wall_gap;
const material_wall_origin = Vec3.init(-10.8, 0, -4.2);

/// Build one static wall made entirely of `mat`.
///
/// The bottom two courses are anchored, so shooting a wall breaks material out
/// of it without turning the whole slab into a falling body immediately.
///
/// Errors: `error.OutOfMemory`.
pub fn materialWall(world: *v.World, mat: u8) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = material_wall_anchor_y;
    _ = try body.fillBox(
        world.gpa,
        IVec3.zero,
        IVec3.init(material_wall_w - 1, material_wall_h - 1, material_wall_d - 1),
        mat,
    );
    try body.refresh(world.gpa);
    body.dirty = false;
    return id;
}

/// World-space origin of the material wall at `index`.
pub fn materialWallOrigin(index: usize) Vec3 {
    return Vec3.init(
        material_wall_origin.x + @as(f32, @floatFromInt(index)) * material_wall_stride,
        material_wall_origin.y,
        material_wall_origin.z,
    );
}

/// Add the material test range to the demo scene.
///
/// One wall is built for every solid material in table order. They stand as
/// separate static bodies in front of the house's path, clear of the house, the
/// tree and the crates.
///
/// Errors: `error.OutOfMemory`.
pub fn materialWalls(world: *v.World) !void {
    for (wall_materials, 0..) |mat, i| {
        const id = try materialWall(world, mat);
        const body = world.get(id).?;
        body.pos = materialWallOrigin(i).add(body.com);
        body.anchorSleepTest();
    }
}

// -- the tower ---------------------------------------------------------------

/// Extent of the tower's square footprint, in voxels.
///
/// Slender on purpose: no wider than one impact crater, so the first blow that
/// lands snaps the shaft in two instead of denting it, and what is left of it
/// keeps falling. A shaft thicker than twice `config.impact_radius_max` cannot
/// be cut through by any single impact however hard.
pub const tower_side = 4;

/// Height of the tower above the ground plane, in voxels.
///
/// Must be tall enough that a toppled tower reaches the house from `tower_x`,
/// and the two together set how far it swings before it lands: it clears the
/// roof ridge until it has turned about forty degrees, which is where the speed
/// that breaks anything comes from.
pub const tower_h = 80;

/// Where the tower's footprint starts, in voxels: west of the house and clear of
/// every voxel of it. Far enough out that a toppled tower turns a long way
/// before it meets the roof, and near enough that it still reaches it.
const tower_x = -50;
const tower_z = 20;

/// Courses of the tower that are concrete rather than brick, from the ground up.
const tower_footing = 8;

/// Courses per voxel of eastward lean, in voxels.
///
/// The tower leans towards the house, which is what makes toppling it decisive:
/// a plumb tower tips so slowly about a narrow ledge that the solver puts it to
/// sleep before it has fallen. Smaller leans further; small enough that the
/// centre of mass passes east of the base's own footprint and the tower stands
/// only because a static body is never integrated. Each course must overlap the
/// one below, so this must be at least 1.
const tower_lean_run = 10;

/// Height `toppleTower` clears the base to, in voxels. Below `tower_footing`, so
/// what it clears is concrete, and no more than `tower_lean_run`, so the base is
/// plumb over every course it clears.
const tower_cut_y = 6;

/// Columns of the base `toppleTower` leaves standing, counted from the west
/// face. Fewer than half of `tower_side`, or the tower's centre of mass stays
/// over what is left and it settles instead of tipping.
const tower_ledge = 1;

/// Eastward offset of course `y`, in voxels.
fn towerLean(y: i32) i32 {
    return @divFloor(y, tower_lean_run);
}

/// Build the tower: a square concrete-footed brick shaft standing on the ground
/// west of the house, leaning towards it.
///
/// One static body of its own, and anchored nowhere, so the first thing that
/// edits it promotes the whole shaft to dynamic; it stands until then because it
/// is left clean. Built in the same lattice as the house and left at the default
/// transform. Shares no voxel with any other scene body. Refreshed and clean on
/// return.
///
/// Errors: `error.OutOfMemory`.
pub fn tower(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;

    const south = tower_z + tower_side - 1;
    var y: i32 = 0;
    while (y < tower_h) : (y += 1) {
        const west = tower_x + towerLean(y);
        const mat = if (y < tower_footing) v.material.concrete else v.material.brick;
        _ = try body.fillBox(
            world.gpa,
            IVec3.init(west, y, tower_z),
            IVec3.init(west + tower_side - 1, y, south),
            mat,
        );
    }

    try body.refresh(world.gpa);
    body.dirty = false;
    return id;
}

/// Bring the tower down on the house: take the base out from under everything
/// but a strip along the west face.
///
///   id: a body built by `tower`; anything else clears nothing meaningful
///
/// The tower is anchored nowhere, so the next collapse promotes what is left --
/// still one component -- to a dynamic body in place, and it then stands on a
/// ledge its centre of mass is not over, so it tips east and comes down across
/// the house. Nothing here changes a body's kind: the collapse phase does that.
///
/// Cut as one box rather than as sphere carves, because the ledge has to survive
/// exactly and a carve wide enough to clear the base in a few shots also reaches
/// into it. `Sweep.shots` is therefore always 1.
///
/// Returns what was removed, marks the body dirty and invalidates the world
/// index. Does not step: the caller decides when the collapse runs.
///
/// Errors: `error.OutOfMemory`.
pub fn toppleTower(world: *v.World, id: v.Body.Id) !Sweep {
    const body = world.get(id) orelse return .{};
    const removed = try body.fillBox(
        world.gpa,
        IVec3.init(tower_x + tower_ledge, 0, tower_z),
        IVec3.init(tower_x + tower_side - 1, tower_cut_y - 1, tower_z + tower_side - 1),
        v.material.air,
    );
    world.invalidateIndex();
    return .{ .removed = removed, .shots = 1 };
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
    try testing.expectEqual(@as(u32, 1), w.physics.bodies.count());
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
    try testing.expectEqual(@as(u32, 13), w.physics.bodies.count());

    var last: v.World.Stats = undefined;
    for (0..400) |_| last = try w.step();
    try testing.expectEqual(@as(u32, 0), last.awake);

    const bed_top = config.voxel_size * @as(f32, @floatFromInt(wall));
    var it = w.physics.bodies.iterator();
    while (it.next()) |e| {
        if (e.ptr.kind != .dynamic) continue;
        const box = e.ptr.worldAabb().?;
        try testing.expect(box.min.y > bed_top - config.voxel_size);
        try testing.expect(box.max.z < 0);
    }
}

test "material walls cover every solid material once" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    try materialWalls(&w);
    try testing.expectEqual(@as(u32, wall_materials.len), w.physics.bodies.count());

    var seen = [_]bool{false} ** 256;
    var it = w.physics.bodies.iterator();
    while (it.next()) |entry| {
        const body = entry.ptr;
        try testing.expectEqual(v.Body.Kind.static, body.kind);
        try testing.expectEqual(material_wall_anchor_y, body.anchor_below);

        var body_material: ?u8 = null;
        var voxels = body.grid.solidIterator();
        while (voxels.next()) |item| {
            if (body_material) |mat| {
                try testing.expectEqual(mat, item.mat);
            } else {
                body_material = item.mat;
            }
        }
        const mat = body_material.?;
        try testing.expect(!seen[mat]);
        seen[mat] = true;
    }

    for (wall_materials) |mat| try testing.expect(seen[mat]);
}

test "the tree stands on the lawn without sharing a voxel with the house" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    const house = try room(&w);
    const planted = try tree(&w);
    try testing.expectEqual(@as(u32, 2), w.physics.bodies.count());

    const house_grid = &w.get(house).?.grid;
    var it = w.get(planted).?.grid.solidIterator();
    var lowest: i32 = std.math.maxInt(i32);
    while (it.next()) |item| {
        try testing.expect(!house_grid.isSolid(item.coord));
        lowest = @min(lowest, item.coord.y);
    }
    try testing.expectEqual(wall, lowest);

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 0), stats.splits);
}

test "cutting the trunk drops the crown as one fragment" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    _ = try room(&w);
    const planted = try tree(&w);

    const body = w.get(planted).?;
    var y: i32 = wall + 4;
    while (y <= wall + 7) : (y += 1) {
        var x: i32 = trunk_x - 1;
        while (x <= trunk_x + 1) : (x += 1) {
            _ = w.carveSphere(body.voxelCenterWorld(IVec3.init(x, y, trunk_z)), cut_radius);
        }
    }

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 1), stats.splits);
    try testing.expectEqual(@as(u32, 1), stats.fragments_created);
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
    for ([_]u8{
        v.material.glass,
        v.material.brick,
        v.material.copper,
        v.material.plastic,
        v.material.cloth,
        v.material.grass,
        v.material.sand,
        v.material.leaves,
    }) |mat| try testing.expect(seen[mat]);
}

test "the tower stands west of the house and shares no voxel with it" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    const house = try room(&w);
    const standing = try tower(&w);
    try testing.expectEqual(@as(u32, 2), w.physics.bodies.count());

    const house_grid = &w.get(house).?.grid;
    var it = w.get(standing).?.grid.solidIterator();
    var highest: i32 = std.math.minInt(i32);
    while (it.next()) |item| {
        try testing.expect(!house_grid.isSolid(item.coord));
        try testing.expect(item.coord.x < 0);
        highest = @max(highest, item.coord.y);
    }
    try testing.expectEqual(tower_h - 1, highest);

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 0), stats.splits);
}

test "toppling the tower leaves it standing on a ledge and tipping east" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    const standing = try tower(&w);
    const sweep = try toppleTower(&w, standing);
    try testing.expect(sweep.removed > 0);
    try testing.expect(sweep.shots > 0);
    try testing.expect(w.get(standing).?.grid.isSolid(IVec3.init(tower_x, 0, tower_z)));
    try testing.expect(!w.get(standing).?.grid.isSolid(IVec3.init(tower_x + tower_side - 1, 0, tower_z)));

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 1), stats.splits);
    try testing.expectEqual(@as(u32, 0), stats.fragments_created);
    try testing.expectEqual(v.Body.Kind.dynamic, w.get(standing).?.kind);

    const started_at = w.get(standing).?.pos.x;
    for (0..180) |_| _ = try w.step();
    try testing.expect(w.get(standing).?.pos.x > started_at);
}

test "the toppled tower comes down on the house and breaks both of them" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();

    const house = try room(&w);
    const standing = try tower(&w);
    _ = try toppleTower(&w, standing);

    const house_before = w.get(house).?.grid.solid;
    const tower_before = w.get(standing).?.grid.solid;
    var sites: u32 = 0;
    var fragments: u32 = 0;
    for (0..240) |_| {
        const s = try w.step();
        sites += s.impact_sites;
        fragments += s.fragments_created;
    }

    try testing.expect(sites > 0);
    try testing.expect(fragments > 0);
    try testing.expect(w.get(house).?.grid.solid < house_before);
    try testing.expect(w.get(standing).?.grid.solid < tower_before);
}

test "every leaf is close enough to wood for the canopy to hold itself" {
    var w = try v.World.init(testing.allocator);
    defer w.deinit();
    const id = try tree(&w);
    const body = w.get(id).?;

    var shed: std.ArrayList(IVec3) = .empty;
    defer shed.deinit(w.gpa);
    try v.destruction.cohesion.unsupported(w.gpa, &body.grid, body.anchor_below, &shed);

    try testing.expectEqual(@as(usize, 0), shed.items.len);

    const stats = try w.step();
    try testing.expectEqual(@as(u32, 0), stats.shed_voxels);
    try testing.expectEqual(@as(u32, 0), stats.splits);
}
