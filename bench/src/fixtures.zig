//! The worlds the benchmark measures.
//!
//! # Determinism
//!
//! There is no randomness anywhere here. Every position comes from an integer
//! lattice, so one binary builds the same geometry on every run and a
//! difference between two runs is measurement noise, while a difference between
//! two builds is real.
//!
//! # Scale
//!
//! Each builder takes a `scale`, so one fixture serves both a fixed scene case
//! and the capacity sweep that pushes the same shape until the frame budget
//! breaks. What `scale` means is per builder and stated on each.
//!
//! # Units
//!
//! Voxel coordinates are integers in a body's own lattice; positions are world
//! metres. One voxel is `config.voxel_size` metres.
//!
//! Every body is left refreshed and clean, so the first measured frame does not
//! pay for a relabelling the setup caused.
//!
//! Allocation: through `world.gpa`, which owns everything built here.
//! Thread safety: none.
const std = @import("std");
const v = @import("engine");

const Vec3 = v.math.Vec3;
const IVec3 = v.math.IVec3;
const World = v.World;
const material = v.material;

/// Edge of one loose block, in voxels. Small enough that a body is cheap and
/// large enough that it collides as a box rather than a point.
const block_span: i32 = 2;

/// Blocks per row before a lattice starts the next one, so a body count grows a
/// pile rather than a line.
const blocks_per_row: u32 = 12;

/// A hollow concrete building, anchored to the ground.
///
///   span: outer edge in voxels; the height is half of it
///
/// Two voxels thick, so a ray that enters through a window crosses open space
/// before it finds the far wall -- which is the traversal cost a scene made of
/// solid blocks never shows.
///
/// Errors: `error.OutOfMemory`.
pub fn building(world: *World, span: u32) !v.Body.Id {
    const wide: i32 = @intCast(span);
    const tall = @divTrunc(wide, 2);

    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = 0;
    _ = try body.fillBoxShell(
        world.gpa,
        IVec3.init(0, 0, 0),
        IVec3.init(wide, tall, wide),
        2,
        material.concrete,
    );
    try body.refresh(world.gpa);
    body.dirty = false;
    return id;
}

/// One solid static cube.
///
///   side: edge in voxels; the body holds `side ^ 3` voxels
///
/// The plainest answer to how much geometry can exist at once: no dynamics, no
/// destruction, nothing derived being rebuilt per frame.
///
/// Errors: `error.OutOfMemory`.
pub fn solidCube(world: *World, side: u32) !v.Body.Id {
    const hi: i32 = @as(i32, @intCast(side)) - 1;

    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = 0;
    _ = try body.fillBox(world.gpa, IVec3.zero, IVec3.init(hi, hi, hi), material.concrete);
    try body.refresh(world.gpa);
    body.dirty = false;
    return id;
}

/// A static concrete floor wide enough for `reach` metres of scene above it.
///
/// Errors: `error.OutOfMemory`.
pub fn floor(world: *World, reach: f32) !v.Body.Id {
    const half: i32 = @intFromFloat(@max(8, reach / v.config.voxel_size));

    const id = try world.addBody(.static);
    const body = world.get(id).?;
    body.anchor_below = 1;
    _ = try body.fillBox(
        world.gpa,
        IVec3.init(-half, 0, -half),
        IVec3.init(half, 1, half),
        material.concrete,
    );
    try body.refresh(world.gpa);
    body.dirty = false;
    return id;
}

/// A floor and `count` loose blocks spread over it in two layers.
///
///   count: dynamic bodies to create
///
/// Spaced so they fall clear of each other before they settle, which is what
/// makes the cost broadphase and island partitioning rather than one deep
/// contact set. See `deepStack` for the other half of that pair.
///
/// Errors: `error.OutOfMemory`.
pub fn looseBlocks(world: *World, count: u32) !void {
    const rows = (count + blocks_per_row - 1) / blocks_per_row;
    _ = try floor(world, @as(f32, @floatFromInt(rows)) * 0.5 + 2.0);

    for (0..count) |i| {
        const index: u32 = @intCast(i);
        const column = index % blocks_per_row;
        const row = (index / blocks_per_row) % blocks_per_row;
        const layer = index / (blocks_per_row * blocks_per_row);
        try addBlock(world, material.concrete, Vec3.init(
            @as(f32, @floatFromInt(column)) * 0.45 + 1.0,
            @as(f32, @floatFromInt(layer)) * 0.6 + 0.6,
            @as(f32, @floatFromInt(row)) * 0.45 + 1.0,
        ), .zero);
    }
}

/// A floor and a square footprint of blocks stacked `layers` deep.
///
///   layers: blocks in the stack's height
///
/// Nearly touching, so they land as one resting pile: contact count and solver
/// cost scale with the height, and the island the solve cannot split scales
/// with it too.
///
/// Errors: `error.OutOfMemory`.
pub fn deepStack(world: *World, layers: u32) !void {
    const footprint: u32 = 4;
    _ = try floor(world, @as(f32, @floatFromInt(layers)) * 0.35 + 2.0);

    for (0..layers) |layer| {
        for (0..footprint) |x| {
            for (0..footprint) |z| {
                try addBlock(world, material.concrete, Vec3.init(
                    @as(f32, @floatFromInt(x)) * 0.32 + 1.0,
                    @as(f32, @floatFromInt(layer)) * 0.32 + 0.35,
                    @as(f32, @floatFromInt(z)) * 0.32 + 1.0,
                ), .zero);
            }
        }
    }
}

/// Cut a building's shell through all the way round, at half its height.
///
///   span: the `span` the building was built with
///
/// Everything above the cut becomes one component with no path to the anchor,
/// so the next step collapses it into a single large fragment and drops it onto
/// what is left. One big body falling, rather than the many small ones
/// `cutColumn` makes.
pub fn severAbove(world: *World, id: v.Body.Id, span: u32) void {
    const wide: i32 = @intCast(span);
    const y = @divTrunc(wide, 4);

    var offset: i32 = 0;
    while (offset <= wide) : (offset += 2) {
        const body = world.get(id) orelse return;
        const runs = [_]IVec3{
            IVec3.init(offset, y, 1),
            IVec3.init(offset, y, wide - 1),
            IVec3.init(1, y, offset),
            IVec3.init(wide - 1, y, offset),
        };
        for (runs) |at| _ = world.carveSphere(body.voxelCenterWorld(at), 0.22);
    }
}

/// A floor and sixteen loose solid cubes of `side` voxels each.
///
///   side: edge of one cube in voxels; the scene holds `16 * side ^ 3` voxels
///
/// The body count is fixed, so this scales voxels that move rather than bodies
/// that collide -- the other axis from `looseBlocks`, which does the reverse.
///
/// Errors: `error.OutOfMemory`.
pub fn dynamicCubes(world: *World, side: u32) !void {
    const lattice: u32 = 4;
    const hi: i32 = @as(i32, @intCast(side)) - 1;
    const pitch = @as(f32, @floatFromInt(side)) * v.config.voxel_size * 1.6;
    _ = try floor(world, pitch * @as(f32, @floatFromInt(lattice)) + 2.0);

    for (0..lattice) |x| {
        for (0..lattice) |z| {
            const body_id = try world.addBody(.dynamic);
            const body = world.get(body_id).?;
            _ = try body.fillBox(
                world.gpa,
                IVec3.zero,
                IVec3.init(hi, hi, hi),
                material.concrete,
            );
            try body.refresh(world.gpa);
            body.pos = Vec3.init(
                @as(f32, @floatFromInt(x)) * pitch + 1.0,
                pitch * 0.5 + 0.4,
                @as(f32, @floatFromInt(z)) * pitch + 1.0,
            );
            body.dirty = false;
        }
    }
}

/// A tall anchored column, cut through at regular heights.
///
///   cuts: severing cuts, each one a row of carved spheres
///
/// One collapse relabels the whole column and splits off every section above
/// the lowest cut, so labelling, the component walk and the fragment budget are
/// all exercised on the first measured frame and the falling stack after it.
///
/// Errors: `error.OutOfMemory`.
pub fn cutColumn(world: *World, cuts: u32) !v.Body.Id {
    const width: i32 = 7;
    const spacing: i32 = 8;
    const height: i32 = @as(i32, @intCast(cuts + 1)) * spacing;

    const id = try world.addBody(.static);
    {
        const body = world.get(id).?;
        body.anchor_below = 0;
        _ = try body.fillBox(
            world.gpa,
            IVec3.zero,
            IVec3.init(width, height, width),
            material.concrete,
        );
        try body.refresh(world.gpa);
        body.dirty = false;
    }

    for (0..cuts) |cut| {
        const y: i32 = (@as(i32, @intCast(cut)) + 1) * spacing;
        const body = world.get(id) orelse break;
        var x: i32 = 0;
        while (x <= width) : (x += 3) {
            _ = world.carveSphere(body.voxelCenterWorld(IVec3.init(x, y, width / 2)), 0.28);
        }
    }
    return id;
}

/// A floor and two equal stacks dropped onto it, concrete beside wood.
///
/// The stacks differ in nothing but their material, so a figure that separates
/// them is per-material contact behaviour and nothing else. Both are given a
/// sideways velocity, because a stack dropped straight down shows restitution
/// and never friction.
///
/// Errors: `error.OutOfMemory`.
pub fn twoMaterials(world: *World) !void {
    _ = try floor(world, 4.0);
    try dropStack(world, material.concrete, 0.6);
    try dropStack(world, material.wood, 2.4);
}

/// Six blocks of one material in two layers, above the floor at `x` metres.
///
/// Errors: `error.OutOfMemory`.
fn dropStack(world: *World, mat: u8, x: f32) !void {
    for (0..2) |layer| {
        for (0..3) |j| {
            try addBlock(world, mat, Vec3.init(
                x,
                @as(f32, @floatFromInt(layer)) * 0.5 + 1.2,
                @as(f32, @floatFromInt(j)) * 0.45 + 1.0,
            ), Vec3.init(1.5, 0, 0));
        }
    }
}

/// One loose block of `mat`, refreshed and left clean.
///
///   at:  centre of mass in world metres
///   vel: initial velocity in metres per second
///
/// Errors: `error.OutOfMemory`.
fn addBlock(world: *World, mat: u8, at: Vec3, vel: Vec3) !void {
    const id = try world.addBody(.dynamic);
    const body = world.get(id).?;
    _ = try body.fillBox(
        world.gpa,
        IVec3.zero,
        IVec3.init(block_span, block_span, block_span),
        mat,
    );
    try body.refresh(world.gpa);
    body.pos = at;
    body.vel = vel;
    body.dirty = false;
}

/// Solid voxels held by every body in `world`.
///
/// Sums each chunk's cached occupancy count, so it costs one pass over the
/// chunks rather than one over the voxels. Call it outside a measurement
/// window.
pub fn voxelCount(world: *World) u64 {
    var total: u64 = 0;
    var bodies = world.physics.bodies.iterator();
    while (bodies.next()) |entry| {
        var chunks = entry.ptr.grid.chunks.valueIterator();
        while (chunks.next()) |chunk| total += chunk.*.solid;
    }
    return total;
}

/// Chunks allocated across every body in `world`.
pub fn chunkCount(world: *World) u32 {
    var total: u32 = 0;
    var bodies = world.physics.bodies.iterator();
    while (bodies.next()) |entry| total += entry.ptr.grid.chunkCount();
    return total;
}

/// Live bodies in `world`, static and dynamic together.
pub fn bodyCount(world: *World) u32 {
    return world.physics.bodies.count();
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "a solid cube holds the voxels its side implies" {
    var world = try World.init(testing.allocator);
    defer world.deinit();

    _ = try solidCube(&world, 8);

    try testing.expectEqual(@as(u64, 8 * 8 * 8), voxelCount(&world));
    try testing.expectEqual(@as(u32, 1), bodyCount(&world));
}

test "a building is hollow, so its shell is a fraction of its volume" {
    var world = try World.init(testing.allocator);
    defer world.deinit();

    _ = try building(&world, 20);

    const solid = voxelCount(&world);
    try testing.expect(solid > 0);
    try testing.expect(solid < 21 * 11 * 21);
}

test "loose blocks make one body each, above one floor" {
    var world = try World.init(testing.allocator);
    defer world.deinit();

    try looseBlocks(&world, 9);

    try testing.expectEqual(@as(u32, 10), bodyCount(&world));
    try testing.expectEqual(@as(u32, 9), world.dynamicCount());
}

test "a deeper stack makes more bodies" {
    var shallow = try World.init(testing.allocator);
    defer shallow.deinit();
    try deepStack(&shallow, 2);

    var deep = try World.init(testing.allocator);
    defer deep.deinit();
    try deepStack(&deep, 4);

    try testing.expect(deep.dynamicCount() > shallow.dynamicCount());
}

test "every fixture leaves its bodies clean, so no frame pays for the setup" {
    var world = try World.init(testing.allocator);
    defer world.deinit();

    _ = try building(&world, 16);
    try twoMaterials(&world);

    var bodies = world.physics.bodies.iterator();
    while (bodies.next()) |entry| try testing.expect(!entry.ptr.dirty);
}

test "severing a building leaves material for the collapse to split" {
    var world = try World.init(testing.allocator);
    defer world.deinit();

    const id = try building(&world, 24);
    const whole = voxelCount(&world);
    severAbove(&world, id, 24);

    try testing.expect(voxelCount(&world) < whole);
    try testing.expect(world.get(id).?.dirty);
}

test "dynamic cubes scale voxels without scaling bodies" {
    var small = try World.init(testing.allocator);
    defer small.deinit();
    try dynamicCubes(&small, 3);

    var large = try World.init(testing.allocator);
    defer large.deinit();
    try dynamicCubes(&large, 6);

    try testing.expectEqual(small.dynamicCount(), large.dynamicCount());
    try testing.expect(voxelCount(&large) > voxelCount(&small));
}

test "cutting a column leaves it in one piece until it is stepped" {
    var world = try World.init(testing.allocator);
    defer world.deinit();

    const id = try cutColumn(&world, 3);

    try testing.expect(world.get(id) != null);
    try testing.expect(voxelCount(&world) > 0);
}

test "a fixture builds the same world twice" {
    var first = try World.init(testing.allocator);
    defer first.deinit();
    try deepStack(&first, 3);

    var second = try World.init(testing.allocator);
    defer second.deinit();
    try deepStack(&second, 3);

    try testing.expectEqual(voxelCount(&first), voxelCount(&second));
    try testing.expectEqual(bodyCount(&first), bodyCount(&second));
    try testing.expectEqual(chunkCount(&first), chunkCount(&second));
}
