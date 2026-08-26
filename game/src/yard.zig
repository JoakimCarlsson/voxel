//! The yard: a brick tower on a canal quay, with warehouses, an overhead pipe
//! and a hoarding around it.
//!
//! Units: voxels in this module, metres once through `Body.voxelCenterWorld`.
//! At `config.voxel_size` the site is 18 x 13 m and the tower stands 8.5 m.
//!
//! The whole site is one static body anchored at `ground_y`, so every building
//! is held up by its own connection to the ground and nothing else. Cut a
//! tower wall and what is above it is on its own.
//!
//! Allocation: building the scene allocates chunks from the world's pool.
//! Nothing here is called from the frame loop.
//!
//! Thread safety: none.
const std = @import("std");
const v = @import("voxel");

const IVec3 = v.math.IVec3;

/// Extent of the site along X, in voxels.
pub const site_w = 180;
/// Extent of the site along Z, in voxels. Z 0 is the far bank of the canal.
pub const site_d = 130;

/// Top of the ground slab, in voxels. Everything at or below it is anchored,
/// so a building stands only while it is joined to this.
pub const ground_y = 3;

/// Last row of the canal, in voxels. The quay wall stands just behind it.
pub const canal_z = 30;
/// Depth of the quay wall in Z, in voxels.
pub const quay_thickness = 4;

/// Footprint of the tower, in voxels: `[tower_x0, tower_x1]` by
/// `[tower_z0, tower_z1]`.
pub const tower_x0 = 76;
pub const tower_x1 = 105;
pub const tower_z0 = 52;
pub const tower_z1 = 81;
/// Height of the tower's wall head, in voxels. The roof sits above it.
pub const tower_h = 88;
/// Thickness of the tower's brick wall, in voxels.
pub const tower_wall = 2;
/// Voxels between one tower floor and the next.
pub const storey = 20;

/// Radius of each `severTower` carve, in metres.
pub const cut_radius = 0.24;

/// Build the site: canal and quay, the tower, two warehouses and an annex, the
/// overhead pipe on its poles, a steel hoarding, conifers and a few crates.
///
/// One static body, every voxel of it connected to the ground slab, so nothing
/// falls until something is cut away. Everything at or below `ground_y` is
/// anchored. Returns the new body, refreshed and clean.
///
/// Errors: `error.OutOfMemory`.
pub fn yard(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    const gpa = world.gpa;

    body.anchor_below = ground_y;

    try ground(gpa, body);
    try canal(gpa, body);
    try tower(gpa, body);
    try warehouses(gpa, body);
    try pipeline(gpa, body);
    try hoarding(gpa, body);
    try planting(gpa, body);
    try props(gpa, body);

    try body.refresh(gpa);
    body.dirty = false;
    return id;
}

/// The ground slab under the whole site, asphalt where the yard is and grass
/// beyond the buildings.
fn ground(gpa: std.mem.Allocator, body: *v.Body) !void {
    const land_z = canal_z + 1;
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(0, 0, land_z),
        IVec3.init(site_w - 1, ground_y - 1, site_d - 1),
        v.material.dirt,
    );
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(0, ground_y, land_z),
        IVec3.init(site_w - 1, ground_y, site_d - 1),
        v.material.asphalt,
    );
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(0, ground_y, 104),
        IVec3.init(site_w - 1, ground_y, site_d - 1),
        v.material.grass,
    );
}

/// The canal bed, its water, and the stone quay wall that holds the yard back.
///
/// The water is a slab of ice: the engine has no fluid, and ice is the one
/// material that both reads as water and lets light through.
fn canal(gpa: std.mem.Allocator, body: *v.Body) !void {
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(0, 0, 0),
        IVec3.init(site_w - 1, 0, canal_z),
        v.material.sand,
    );
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(0, 1, 0),
        IVec3.init(site_w - 1, 2, canal_z - 1),
        v.material.ice,
    );
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(0, 0, canal_z + 1 - quay_thickness),
        IVec3.init(site_w - 1, ground_y + 1, canal_z),
        v.material.stone,
    );
}

/// The tower: a square brick shaft with a floor every `storey`, a window on
/// each storey of the two faces that show, and a pitched wooden cap.
fn tower(gpa: std.mem.Allocator, body: *v.Body) !void {
    try shaft(gpa, body);
    try towerFloors(gpa, body);
    try towerOpenings(gpa, body);
    try gableRoof(gpa, body, tower_x0 - 1, tower_x1 + 1, tower_z0 - 1, tower_z1 + 1, tower_h + 1, v.material.wood);
}

/// The four brick walls of the tower, from the ground to the wall head.
fn shaft(gpa: std.mem.Allocator, body: *v.Body) !void {
    const brick = v.material.brick;
    const y0 = ground_y + 1;
    _ = try v.edit.fillBox(gpa, body, IVec3.init(tower_x0, y0, tower_z0), IVec3.init(tower_x1, tower_h, tower_z0 + tower_wall - 1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(tower_x0, y0, tower_z1 - tower_wall + 1), IVec3.init(tower_x1, tower_h, tower_z1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(tower_x0, y0, tower_z0), IVec3.init(tower_x0 + tower_wall - 1, tower_h, tower_z1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(tower_x1 - tower_wall + 1, y0, tower_z0), IVec3.init(tower_x1, tower_h, tower_z1), brick);
}

/// A boarded floor at every storey, spanning wall to wall.
fn towerFloors(gpa: std.mem.Allocator, body: *v.Body) !void {
    var y: i32 = ground_y + storey;
    while (y < tower_h) : (y += storey) {
        _ = try v.edit.fillBox(
            gpa,
            body,
            IVec3.init(tower_x0 + tower_wall, y, tower_z0 + tower_wall),
            IVec3.init(tower_x1 - tower_wall, y, tower_z1 - tower_wall),
            v.material.wood,
        );
    }
}

/// A window on each storey of the front and left faces, glazed and carried on a
/// steel lintel.
fn towerOpenings(gpa: std.mem.Allocator, body: *v.Body) !void {
    const mid_x = @divFloor(tower_x0 + tower_x1, 2);
    const mid_z = @divFloor(tower_z0 + tower_z1, 2);

    var y: i32 = ground_y + 6;
    while (y + 11 < tower_h) : (y += storey) {
        try window(gpa, body, IVec3.init(mid_x - 4, y, tower_z0), IVec3.init(mid_x + 4, y + 10, tower_z0 + tower_wall - 1));
        try window(gpa, body, IVec3.init(tower_x0, y, mid_z - 4), IVec3.init(tower_x0 + tower_wall - 1, y + 10, mid_z + 4));
    }

    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(mid_x - 4, ground_y + 1, tower_z1 - tower_wall + 1),
        IVec3.init(mid_x + 4, ground_y + 15, tower_z1),
        v.material.wood,
    );
}

/// Glaze `lo` to `hi` and put a steel lintel across its head.
fn window(gpa: std.mem.Allocator, body: *v.Body, lo: IVec3, hi: IVec3) !void {
    _ = try v.edit.fillBox(gpa, body, lo, hi, v.material.glass);
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(lo.x - 1, hi.y + 1, lo.z),
        IVec3.init(hi.x + 1, hi.y + 2, hi.z),
        v.material.steel,
    );
}

/// The two brick warehouses flanking the tower, and the low annex in front of
/// it.
fn warehouses(gpa: std.mem.Allocator, body: *v.Body) !void {
    try warehouse(gpa, body, 6, 70, 46, 92, 40);
    try warehouse(gpa, body, 112, 172, 50, 90, 34);
    try warehouse(gpa, body, 78, 104, 84, 102, 20);
}

/// One brick shed from `x0`,`z0` to `x1`,`z1` with its wall head at `head`, a
/// gable roof over it and a boarded door in its front wall.
fn warehouse(gpa: std.mem.Allocator, body: *v.Body, x0: i32, x1: i32, z0: i32, z1: i32, head: i32) !void {
    const brick = v.material.brick;
    const y0 = ground_y + 1;
    const t = 2;

    _ = try v.edit.fillBox(gpa, body, IVec3.init(x0, y0, z0), IVec3.init(x1, head, z0 + t - 1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(x0, y0, z1 - t + 1), IVec3.init(x1, head, z1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(x0, y0, z0), IVec3.init(x0 + t - 1, head, z1), brick);
    _ = try v.edit.fillBox(gpa, body, IVec3.init(x1 - t + 1, y0, z0), IVec3.init(x1, head, z1), brick);

    const door_x = @divFloor(x0 + x1, 2);
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(door_x - 5, y0, z0),
        IVec3.init(door_x + 5, y0 + 13, z0 + t - 1),
        v.material.wood,
    );
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(door_x - 6, y0 + 14, z0),
        IVec3.init(door_x + 6, y0 + 15, z0 + t - 1),
        v.material.steel,
    );

    try gableRoof(gpa, body, x0 - 1, x1 + 1, z0 - 1, z1 + 1, head + 1, v.material.wood);
}

/// Two courses of planks over a pitch that rises one voxel per two of run from
/// each eave to a ridge along X, plus the brick gable filling each end.
///
/// `base` is the height of the eaves. Asserts the span is at least two voxels
/// deep.
fn gableRoof(gpa: std.mem.Allocator, body: *v.Body, x0: i32, x1: i32, z0: i32, z1: i32, base: i32, mat: u8) !void {
    std.debug.assert(z1 > z0);
    var z: i32 = z0;
    while (z <= z1) : (z += 1) {
        const rise = @divFloor(@min(z - z0, z1 - z), 2);
        const y = base + rise;
        _ = try v.edit.fillBox(gpa, body, IVec3.init(x0, y, z), IVec3.init(x1, y + 1, z), mat);
        if (rise == 0) continue;
        _ = try v.edit.fillBox(gpa, body, IVec3.init(x0, base, z), IVec3.init(x0 + 1, y - 1, z), v.material.brick);
        _ = try v.edit.fillBox(gpa, body, IVec3.init(x1 - 1, base, z), IVec3.init(x1, y - 1, z), v.material.brick);
    }
}

/// The overhead pipe: a copper run carried across the yard on wooden poles.
///
/// The poles are what hold it up, so cutting one drops the span it carried.
fn pipeline(gpa: std.mem.Allocator, body: *v.Body) !void {
    const pipe_y = 56;
    const pipe_z = 38;

    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(0, pipe_y, pipe_z),
        IVec3.init(site_w - 1, pipe_y + 4, pipe_z + 4),
        v.material.copper,
    );

    var x: i32 = 12;
    while (x < site_w) : (x += 52) {
        _ = try v.edit.fillBox(
            gpa,
            body,
            IVec3.init(x, ground_y + 1, pipe_z + 1),
            IVec3.init(x + 3, pipe_y - 1, pipe_z + 3),
            v.material.wood,
        );
    }
}

/// The steel hoarding along the right of the yard, on a low concrete kerb.
fn hoarding(gpa: std.mem.Allocator, body: *v.Body) !void {
    const z = 100;
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(112, ground_y + 1, z),
        IVec3.init(site_w - 1, ground_y + 2, z + 2),
        v.material.concrete,
    );
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(112, ground_y + 3, z + 1),
        IVec3.init(site_w - 1, ground_y + 24, z + 1),
        v.material.steel,
    );
}

/// Three conifers along the back of the site.
fn planting(gpa: std.mem.Allocator, body: *v.Body) !void {
    for ([_]i32{ 24, 96, 152 }, [_]i32{ 118, 122, 116 }) |x, z| {
        try conifer(gpa, body, x, z);
    }
}

/// One conifer at `x`,`z`: a wooden stem inside a cone of leaves that narrows
/// two voxels of radius for every five of height.
fn conifer(gpa: std.mem.Allocator, body: *v.Body, x: i32, z: i32) !void {
    const height = 46;
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(x - 1, ground_y + 1, z - 1),
        IVec3.init(x + 1, ground_y + height, z + 1),
        v.material.wood,
    );

    var y: i32 = ground_y + 8;
    while (y <= ground_y + height) : (y += 1) {
        const r = @divFloor((ground_y + height - y) * 2, 5) + 1;
        _ = try v.edit.fillBox(
            gpa,
            body,
            IVec3.init(x - r, y, z - r),
            IVec3.init(x + r, y, z + r),
            v.material.leaves,
        );
    }
}

/// Loose kit around the yard: stacked crates and a pallet of bricks, all part
/// of the site body until something knocks them off it.
fn props(gpa: std.mem.Allocator, body: *v.Body) !void {
    for ([_]i32{ 34, 34, 46 }, [_]i32{ 0, 8, 0 }) |x, lift| {
        _ = try v.edit.fillBox(
            gpa,
            body,
            IVec3.init(x, ground_y + 1 + lift, 36),
            IVec3.init(x + 7, ground_y + 8 + lift, 43),
            v.material.wood,
        );
    }
    _ = try v.edit.fillBox(
        gpa,
        body,
        IVec3.init(120, ground_y + 1, 36),
        IVec3.init(136, ground_y + 6, 46),
        v.material.brick,
    );
}

/// What a sweep of carves removed.
pub const Sweep = struct {
    /// Voxels removed across every carve.
    removed: u32 = 0,
    /// Carves performed.
    shots: u32 = 0,
};

/// Cut through the tower's front and left walls just above the ground, leaving
/// it standing on two.
///
///   id: a body built by `yard`; anything else carves nothing meaningful
///
/// Returns what was removed. Marks the body dirty and wakes it, but does not
/// step: the caller decides when the collapse runs. Never allocates.
pub fn severTower(world: *v.World, id: v.Body.Id) Sweep {
    var out: Sweep = .{};
    const cut_y = ground_y + 8;

    var x: i32 = tower_x0;
    while (x <= tower_x1) : (x += 3) {
        const body = world.get(id) orelse break;
        out.removed += world.carveSphere(body.voxelCenterWorld(IVec3.init(x, cut_y, tower_z0)), cut_radius);
        out.shots += 1;
    }

    var z: i32 = tower_z0;
    while (z <= tower_z1) : (z += 3) {
        const body = world.get(id) orelse break;
        out.removed += world.carveSphere(body.voxelCenterWorld(IVec3.init(tower_x0, cut_y, z)), cut_radius);
        out.shots += 1;
    }
    return out;
}

const testing = std.testing;

test "the site stands on its own ground and nothing else" {
    var world = try v.World.init(testing.allocator);
    defer world.deinit();

    const id = try yard(&world);
    const body = world.get(id).?;
    try testing.expectEqual(v.Body.Kind.static, body.kind);
    try testing.expectEqual(@as(i32, ground_y), body.anchor_below);
    try testing.expect(!body.dirty);
    try testing.expect(body.grid.solid > 0);
    try testing.expect(body.grid.solid <= v.config.budget.stress_voxels);

    var labeling = try v.connectivity.label(
        testing.allocator,
        &body.grid,
        v.connectivity.BelowHeight{ .y = ground_y },
    );
    defer labeling.deinit(testing.allocator);
    try testing.expectEqual(@as(u32, 0), labeling.unanchoredCount());
}

test "the site holds itself up for a hundred frames" {
    var world = try v.World.init(testing.allocator);
    defer world.deinit();

    const id = try yard(&world);
    const before = world.get(id).?.grid.solid;

    for (0..100) |_| {
        const stats = try world.step();
        try testing.expectEqual(@as(u32, 0), stats.stress_failures);
        try testing.expectEqual(@as(u32, 0), stats.impact_failures);
    }

    try testing.expectEqual(before, world.get(id).?.grid.solid);
    try testing.expectEqual(@as(u32, 1), world.last.bodies);
}

test "cutting two of the tower's walls brings the shaft down" {
    var world = try v.World.init(testing.allocator);
    defer world.deinit();

    const id = try yard(&world);
    const sweep = severTower(&world, id);
    try testing.expect(sweep.removed > 0);

    var splits: u32 = 0;
    for (0..240) |_| splits += (try world.step()).splits;
    try testing.expect(splits > 0);
    try testing.expect(world.last.bodies > 1);
}
