//! What the harness measures: the fixed scenes, and the axes a sweep scales.
//!
//! # A case
//!
//! One world, one camera, and the per-frame work the harness does on top of
//! `World.step`. Everything about it is fixed, so two runs of one binary differ
//! only in timing.
//!
//! # An axis
//!
//! A case with one number left open. `Axis.at` fills it in, so a sweep runs the
//! same code path a scene case does and the two are directly comparable.
//!
//! # Adding one
//!
//! A new case goes in `scenes`, a new axis in `axes`. Names are matched by
//! `--case` and printed in every report, so renaming one breaks comparison with
//! recorded runs -- as renaming a counter does.
//!
//! Allocation: none here; a case's `build` allocates through the world it is
//! given. Thread safety: none.
const std = @import("std");
const v = @import("engine");

const fixtures = @import("fixtures.zig");

const Vec3 = v.math.Vec3;
const World = v.World;

/// A viewpoint, as two points rather than two angles.
///
/// Camera position dominates render cost, so a case says where it looks from
/// and what it looks at and lets the angles follow.
pub const Eye = struct {
    /// Eye position in world metres.
    from: Vec3,
    /// Point the eye is aimed at, in world metres.
    at: Vec3,

    /// The camera this viewpoint describes.
    ///
    /// A degenerate viewpoint, with `at` equal to `from`, looks along -Z.
    pub fn camera(e: Eye) v.view.Camera {
        const d = e.at.sub(e.from);
        if (d.len() == 0) return .{ .pos = e.from };
        const dir = d.normalize();
        return .{
            .pos = e.from,
            .yaw = std.math.atan2(dir.x, -dir.z),
            .pitch = std.math.asin(std.math.clamp(dir.y, -1, 1)),
        };
    }
};

/// One thing the harness measures.
pub const Case = struct {
    /// Matched by `--case` and printed with the results. Stable across runs.
    name: []const u8,
    /// What this case exercises, printed above its figures.
    stresses: []const u8,
    /// Builds the world. Must be deterministic, and must leave every body clean.
    build: *const fn (*World, u32) anyerror!void,
    /// What `build` takes; what it means is the builder's.
    scale: u32,
    eye: Eye,
    /// Frames to discard before measuring, or null for `options.default_warmup`.
    warmup: ?u32 = null,
    /// CPU raycasts fired per frame, after the step. Zero leaves the query
    /// counters out of the report entirely.
    ///
    /// The directions come from an integer lattice, so the same rays are fired
    /// every frame and on every run.
    queries: u32 = 0,
    /// Spheres carved per frame, before the step.
    ///
    /// Sites walk a fixed lattice over the scene, one per carve, so a run
    /// carves fresh material until the lattice wraps. Past that the carves land
    /// in air and cost nothing, which `carved_voxels` per frame makes visible.
    carves: u32 = 0,
    /// Radius of a carved sphere, in world metres.
    carve_radius: f32 = 0.25,
    /// Corner the carve lattice starts at, in world metres.
    carve_origin: Vec3 = .zero,
    /// Spacing between carve sites, in world metres.
    carve_pitch: f32 = 0.2,
    /// Sites along one row of the carve lattice before it steps up.
    carve_row: u32 = 60,
};

/// Outer edge of the building the scene cases share, in voxels.
///
/// Eight metres at `config.voxel_size`, hollow and two voxels thick, which is
/// roughly a room a player walks through.
const building_span: u32 = 80;

/// The building the carving case cuts into, in voxels.
///
/// Larger than `building_span` so the carve lattice has more sites than a
/// default run has frames.
const carved_span: u32 = 120;

/// The fixed scenes, in report order.
pub const scenes = [_]Case{
    .{
        .name = "room",
        .stresses = "a hollow building seen from outside: the render baseline, nothing dynamic",
        .build = buildRoom,
        .scale = building_span,
        .eye = .{ .from = Vec3.init(13, 6, 15), .at = Vec3.init(4, 2, 4) },
        .warmup = 30,
    },
    .{
        .name = "room_inside",
        .stresses = "the camera inside it: grazing rays along walls, every pixel on geometry",
        .build = buildRoom,
        .scale = building_span,
        .eye = .{ .from = Vec3.init(4, 1.5, 4), .at = Vec3.init(7.5, 1.2, 7.5) },
        .warmup = 30,
    },
    .{
        .name = "wall_cut",
        .stresses = "one large fragment severed and falling: collapse, labelling, contacts against static world",
        .build = buildWallCut,
        .scale = building_span,
        .eye = .{ .from = Vec3.init(13, 6, 15), .at = Vec3.init(4, 2, 4) },
        .warmup = 0,
    },
    .{
        .name = "tower",
        .stresses = "a column cut at nine heights: many fragments at once, splits and the fragment budget",
        .build = buildTower,
        .scale = 9,
        .eye = .{ .from = Vec3.init(4, 4, 6), .at = Vec3.init(0.4, 3, 0.4) },
        .warmup = 0,
    },
    .{
        .name = "pile",
        .stresses = "seventy loose blocks over a floor: broadphase, islands, and whether a scene settles",
        .build = buildPile,
        .scale = 72,
        .eye = .{ .from = Vec3.init(6, 4, 9), .at = Vec3.init(1.5, 0.6, 1.5) },
    },
    .{
        .name = "pile_queries",
        .stresses = "the same pile with 256 CPU raycasts a frame: the query broadphase and the voxel walk",
        .build = buildPile,
        .scale = 72,
        .eye = .{ .from = Vec3.init(6, 4, 9), .at = Vec3.init(1.5, 0.6, 1.5) },
        .queries = 256,
    },
    .{
        .name = "stack",
        .stresses = "a footprint stacked twelve deep: one island the solve cannot split",
        .build = buildStack,
        .scale = 12,
        .eye = .{ .from = Vec3.init(4, 3, 5), .at = Vec3.init(1.5, 1, 1.5) },
    },
    .{
        .name = "mixed",
        .stresses = "concrete beside wood, dropped and sliding: per-material friction and restitution",
        .build = buildMixed,
        .scale = 0,
        .eye = .{ .from = Vec3.init(3.2, 2.6, 6.0), .at = Vec3.init(1.5, 0.6, 1.2) },
    },
    .{
        .name = "carving",
        .stresses = "a sphere carved into static geometry every frame: damage, relabelling, refresh",
        .build = buildCarved,
        .scale = carved_span,
        .eye = .{ .from = Vec3.init(18, 8, 20), .at = Vec3.init(6, 3, 6) },
        .warmup = 30,
        .carves = 1,
        .carve_origin = Vec3.init(0.15, 0.5, 0.15),
        .carve_row = 55,
    },
};

/// Which of a case's numbers a sweep turns.
pub const Scaled = enum {
    /// The `scale` the fixture is built with.
    fixture,
    /// Spheres carved per frame, with the fixture held fixed.
    carves,
};

/// One dimension a sweep pushes until the frame budget breaks.
pub const Axis = struct {
    /// Matched by `--case` and printed with the results. Stable across runs.
    name: []const u8,
    /// The question the limit answers, printed above its ladder.
    measures: []const u8,
    /// The case each rung runs, with one number left for `at` to fill in.
    template: Case,
    /// Which of that case's numbers the scale sets.
    scales: Scaled,
    /// First rung.
    start: u32,
    /// Largest scale the sweep will try. Reaching it means the engine never got
    /// slow enough, which is an answer of its own.
    ceiling: u32,

    /// The case this axis runs at `scale`.
    pub fn at(self: Axis, scale: u32) Case {
        var case = self.template;
        switch (self.scales) {
            .fixture => case.scale = scale,
            .carves => case.carves = scale,
        }
        return case;
    }
};

/// The scaling sweeps, in report order.
pub const axes = [_]Axis{
    .{
        .name = "voxels_static",
        .measures = "voxels of static geometry that can exist at once",
        .template = .{
            .name = "voxels_static",
            .stresses = "one solid static cube: storage, chunk count and scene packing",
            .build = buildCube,
            .scale = 0,
            .eye = .{ .from = Vec3.init(20, 14, 24), .at = Vec3.init(3, 3, 3) },
            .warmup = 20,
        },
        .scales = .fixture,
        .start = 32,
        .ceiling = 512,
    },
    .{
        .name = "voxels_dynamic",
        .measures = "voxels that can be moving at once, over a fixed sixteen bodies",
        .template = .{
            .name = "voxels_dynamic",
            .stresses = "sixteen solid cubes falling and resting: surface rebuild, contacts per body",
            .build = buildDynamicCubes,
            .scale = 0,
            .eye = .{ .from = Vec3.init(10, 6, 12), .at = Vec3.init(2, 1, 2) },
        },
        .scales = .fixture,
        .start = 4,
        .ceiling = 96,
    },
    .{
        .name = "bodies",
        .measures = "loose bodies that can rest over a floor at once",
        .template = .{
            .name = "bodies",
            .stresses = "small blocks spread over a floor: broadphase pairs and island partitioning",
            .build = buildPile,
            .scale = 0,
            .eye = .{ .from = Vec3.init(8, 6, 11), .at = Vec3.init(2, 0.6, 2) },
        },
        .scales = .fixture,
        .start = 32,
        .ceiling = @intCast(v.config.budget.bodies - 1),
    },
    .{
        .name = "contacts",
        .measures = "stack depth the solver holds, which is the island it cannot split",
        .template = .{
            .name = "contacts",
            .stresses = "one deep resting pile: contact generation, reduction and the solve",
            .build = buildStack,
            .scale = 0,
            .eye = .{ .from = Vec3.init(6, 5, 8), .at = Vec3.init(1.5, 1.5, 1.5) },
        },
        .scales = .fixture,
        .start = 4,
        .ceiling = 240,
    },
    .{
        .name = "destruction",
        .measures = "spheres that can be carved out of static geometry each frame",
        .template = .{
            .name = "destruction",
            .stresses = "repeated carves into one static body: damage, relabelling and refresh",
            .build = buildCarved,
            .scale = carved_span,
            .eye = .{ .from = Vec3.init(18, 8, 20), .at = Vec3.init(6, 3, 6) },
            .warmup = 20,
            .carve_origin = Vec3.init(0.15, 0.5, 0.15),
            .carve_row = 55,
        },
        .scales = .carves,
        .start = 1,
        .ceiling = 512,
    },
};

/// The case named `name`, or null when nothing is called that.
pub fn scene(name: []const u8) ?Case {
    for (scenes) |case| {
        if (std.mem.eql(u8, case.name, name)) return case;
    }
    return null;
}

/// The axis named `name`, or null when nothing is called that.
pub fn axis(name: []const u8) ?Axis {
    for (axes) |a| {
        if (std.mem.eql(u8, a.name, name)) return a;
    }
    return null;
}

// -- the worlds --------------------------------------------------------------

fn buildRoom(world: *World, scale: u32) !void {
    _ = try fixtures.building(world, scale);
}

fn buildWallCut(world: *World, scale: u32) !void {
    const id = try fixtures.building(world, scale);
    fixtures.severAbove(world, id, scale);
}

fn buildTower(world: *World, scale: u32) !void {
    _ = try fixtures.cutColumn(world, scale);
}

fn buildPile(world: *World, scale: u32) !void {
    try fixtures.looseBlocks(world, scale);
}

fn buildStack(world: *World, scale: u32) !void {
    try fixtures.deepStack(world, scale);
}

fn buildMixed(world: *World, scale: u32) !void {
    _ = scale;
    try fixtures.twoMaterials(world);
}

fn buildCube(world: *World, scale: u32) !void {
    _ = try fixtures.solidCube(world, scale);
}

fn buildDynamicCubes(world: *World, scale: u32) !void {
    try fixtures.dynamicCubes(world, scale);
}

fn buildCarved(world: *World, scale: u32) !void {
    _ = try fixtures.building(world, scale);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "every case and axis name is unique, so a baseline row means one thing" {
    for (scenes, 0..) |a, i| {
        for (scenes[i + 1 ..]) |b| try testing.expect(!std.mem.eql(u8, a.name, b.name));
    }
    for (axes, 0..) |a, i| {
        for (axes[i + 1 ..]) |b| try testing.expect(!std.mem.eql(u8, a.name, b.name));
    }
}

test "every case and axis says what it stresses" {
    for (scenes) |case| {
        try testing.expect(case.name.len > 0);
        try testing.expect(case.stresses.len > 0);
    }
    for (axes) |a| {
        try testing.expect(a.measures.len > 0);
        try testing.expect(a.template.stresses.len > 0);
        try testing.expect(a.start > 0);
        try testing.expect(a.ceiling > a.start);
    }
}

test "a case is found by the name a report prints" {
    try testing.expect(scene("pile") != null);
    try testing.expect(scene("nothing_like_this") == null);
    try testing.expect(axis("voxels_static") != null);
    try testing.expect(axis("nothing_like_this") == null);
}

test "an axis turns exactly the number it says it turns" {
    const fixture: Axis = .{
        .name = "f",
        .measures = "m",
        .template = .{
            .name = "f",
            .stresses = "s",
            .build = buildCube,
            .scale = 1,
            .eye = .{ .from = .zero, .at = .zero },
            .carves = 3,
        },
        .scales = .fixture,
        .start = 1,
        .ceiling = 2,
    };
    try testing.expectEqual(@as(u32, 8), fixture.at(8).scale);
    try testing.expectEqual(@as(u32, 3), fixture.at(8).carves);

    var carving = fixture;
    carving.scales = .carves;
    try testing.expectEqual(@as(u32, 1), carving.at(8).scale);
    try testing.expectEqual(@as(u32, 8), carving.at(8).carves);
}

test "a viewpoint aims the camera at what it says it looks at" {
    const eye: Eye = .{ .from = Vec3.init(10, 5, 10), .at = Vec3.init(0, 1, 0) };
    const cam = eye.camera();
    const forward = cam.basis().forward;
    const wanted = eye.at.sub(eye.from).normalize();

    try testing.expectApproxEqAbs(wanted.x, forward.x, 1e-4);
    try testing.expectApproxEqAbs(wanted.y, forward.y, 1e-4);
    try testing.expectApproxEqAbs(wanted.z, forward.z, 1e-4);
}

test "a viewpoint that looks at itself still gives a usable camera" {
    const cam = (Eye{ .from = Vec3.init(1, 2, 3), .at = Vec3.init(1, 2, 3) }).camera();
    try testing.expectApproxEqAbs(@as(f32, 1), cam.basis().forward.len(), 1e-5);
}

test "every scene builds a world with bodies in it" {
    for (scenes) |case| {
        var world = try World.init(testing.allocator);
        defer world.deinit();
        try case.build(&world, case.scale);
        try testing.expect(fixtures.bodyCount(&world) > 0);
        try testing.expect(fixtures.voxelCount(&world) > 0);
    }
}

test "every axis builds a world at its first rung" {
    for (axes) |a| {
        const case = a.at(a.start);
        var world = try World.init(testing.allocator);
        defer world.deinit();
        try case.build(&world, case.scale);
        try testing.expect(fixtures.voxelCount(&world) > 0);
    }
}
