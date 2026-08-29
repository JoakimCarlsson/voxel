//! The body registry drawn over the scene: bounding boxes, centres of mass and
//! velocities, coloured by body state.
//!
//! Boxes are the `Body.worldAabb` the broadphase indexes, so a box that lags
//! the voxels means the body is dirty and has not been refreshed. A body with
//! no solid voxels has no box and is skipped by every part.
//!
//! The centre-of-mass marker sits at `Body.pos`, which is the world centre of
//! mass rather than the voxel origin.
//!
//! Not depth tested; see `wireframe.zig`.
//!
//! Allocation: none.
//!
//! Thread safety: none. Reads the registry, so it is illegal mid-step.
const std = @import("std");
const canvas = @import("canvas.zig");
const core = @import("core");
const view = @import("../camera.zig");
const wireframe = @import("wireframe.zig");
const Body = @import("../../physics/body/rigid_body.zig");
const World = @import("../../simulation/world.zig");

const Vec3 = core.math.Vec3;

/// What to draw. Everything is off by default.
pub const Options = struct {
    /// One wireframe box per body, at its world bounds.
    bounds: bool = false,
    /// A three-armed marker at each body's centre of mass.
    center_of_mass: bool = false,
    /// A segment from each centre of mass along the body's linear velocity.
    velocity: bool = false,
    colors: Colors = .default,
    /// Half-length of a centre-of-mass marker arm, in metres.
    marker_radius: f32 = core.constants.voxel_size * 1.5,
    /// Seconds of travel a velocity segment represents, so its length is where
    /// the body reaches in that time.
    velocity_seconds: f32 = 0.15,
    /// Speed below which a velocity segment is not drawn, in m/s.
    velocity_min: f32 = 0.05,
};

/// Box colour per body state, as `0x00RRGGBB`.
pub const Colors = struct {
    /// Static geometry that was authored, not settled into place.
    static: canvas.Color = 0x3a4450,
    /// Dynamic and being solved this frame.
    awake: canvas.Color = 0x46d16a,
    /// Dynamic but asleep: in the registry, out of the solver.
    asleep: canvas.Color = 0xd8c04a,
    /// Debris the settle pass turned back into static geometry.
    settled: canvas.Color = 0x2f8f9a,
    /// Moved by its own velocity, never by the solver.
    kinematic: canvas.Color = 0x4a90d8,
    /// Overlap-reporting only, never collided against.
    sensor: canvas.Color = 0xc060c0,
    /// Centre-of-mass markers, whatever the body's state.
    center_of_mass: canvas.Color = 0xf0f0f0,
    /// Velocity segments, whatever the body's state.
    velocity: canvas.Color = 0xe86a3a,

    pub const default: Colors = .{};
};

/// How much was drawn.
pub const Stats = struct {
    boxes: u32 = 0,
    markers: u32 = 0,
    velocities: u32 = 0,
};

/// Draw the enabled parts for every body with solid voxels.
///
///   target: the debug layer canvas, at client resolution
///   cam:    the camera the scene was rendered from, or nothing lines up with it
///
/// Returns what was drawn. Never allocates.
///
/// Complexity: O(bodies); twelve projected segments per box, three per marker.
pub fn draw(target: *canvas.Canvas, cam: view.Camera, world: *World, opts: Options) Stats {
    var stats: Stats = .{};
    if (!opts.bounds and !opts.center_of_mass and !opts.velocity) return stats;

    var it = world.bodies.iterator();
    while (it.next()) |e| {
        const body = e.ptr;
        const box = body.worldAabb() orelse continue;

        if (opts.bounds) {
            wireframe.aabb(target, cam, box.min, box.max, colorFor(body, opts.colors));
            stats.boxes += 1;
        }
        if (opts.center_of_mass) {
            wireframe.cross(target, cam, body.pos, opts.marker_radius, opts.colors.center_of_mass);
            stats.markers += 1;
        }
        if (opts.velocity and body.vel.lenSq() > opts.velocity_min * opts.velocity_min) {
            const tip = body.pos.add(body.vel.scale(opts.velocity_seconds));
            wireframe.line(target, cam, body.pos, tip, opts.colors.velocity);
            stats.velocities += 1;
        }
    }
    return stats;
}

/// The colour `body`'s state maps to.
fn colorFor(body: *const Body, colors: Colors) canvas.Color {
    return switch (body.kind) {
        .kinematic => colors.kinematic,
        .sensor => colors.sensor,
        .static => if (body.settled) colors.settled else colors.static,
        .dynamic => if (body.asleep) colors.asleep else colors.awake,
    };
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const IVec3 = core.math.IVec3;
const material = @import("voxel").material;

fn testTarget(pixels: []canvas.Color, alpha: []u8, w: u32, h: u32) canvas.Canvas {
    @memset(pixels, 0);
    @memset(alpha, 0);
    return canvas.Canvas.initLayered(pixels, alpha, w, h);
}

test "a body with no voxels contributes nothing" {
    var pixels: [32 * 32]canvas.Color = undefined;
    var alpha: [32 * 32]u8 = undefined;
    var target = testTarget(&pixels, &alpha, 32, 32);

    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try w.addBody(.dynamic);

    const stats = draw(&target, .{}, &w, .{ .bounds = true, .center_of_mass = true });
    try testing.expectEqual(@as(u32, 0), stats.boxes);
    try testing.expectEqual(@as(u32, 0), stats.markers);
}

test "each body with voxels contributes one box and one marker" {
    var pixels: [64 * 64]canvas.Color = undefined;
    var alpha: [64 * 64]u8 = undefined;
    var target = testTarget(&pixels, &alpha, 64, 64);

    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try World.testAddCube(&w, .dynamic, Vec3.init(0, 0, -6));
    _ = try World.testAddCube(&w, .static, Vec3.init(2, 0, -6));

    const stats = draw(&target, .{}, &w, .{ .bounds = true, .center_of_mass = true });
    try testing.expectEqual(@as(u32, 2), stats.boxes);
    try testing.expectEqual(@as(u32, 2), stats.markers);
}

test "nothing is drawn when every part is off" {
    var pixels: [32 * 32]canvas.Color = undefined;
    var alpha: [32 * 32]u8 = undefined;
    var target = testTarget(&pixels, &alpha, 32, 32);

    var w = try World.init(testing.allocator);
    defer w.deinit();
    _ = try World.testAddCube(&w, .dynamic, Vec3.init(0, 0, -6));

    const stats = draw(&target, .{}, &w, .{});
    try testing.expectEqual(@as(u32, 0), stats.boxes);
    for (pixels) |px| try testing.expectEqual(@as(canvas.Color, 0), px);
}

test "a velocity segment is drawn only above the speed threshold" {
    var pixels: [64 * 64]canvas.Color = undefined;
    var alpha: [64 * 64]u8 = undefined;
    var target = testTarget(&pixels, &alpha, 64, 64);

    var w = try World.init(testing.allocator);
    defer w.deinit();
    const id = try World.testAddCube(&w, .dynamic, Vec3.init(0, 0, -6));
    const body = w.get(id).?;

    body.vel = Vec3.zero;
    try testing.expectEqual(@as(u32, 0), draw(&target, .{}, &w, .{ .velocity = true }).velocities);

    body.vel = Vec3.init(0, 4, 0);
    try testing.expectEqual(@as(u32, 1), draw(&target, .{}, &w, .{ .velocity = true }).velocities);
}

test "the centre of mass marker follows pos rather than the voxel origin" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(3, 3, 3), Vec3.init(7, 5, -2), material.concrete);
    const body = w.get(id).?;

    try testing.expectEqual(Vec3.init(7, 5, -2), body.pos);

    const box = body.worldAabb().?;
    try testing.expect(body.pos.x > box.min.x and body.pos.x < box.max.x);
    try testing.expect(body.pos.y > box.min.y and body.pos.y < box.max.y);
}

test "state picks the box colour" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const id = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0, 5, 0), material.concrete);
    const body = w.get(id).?;
    const colors: Colors = .default;

    try testing.expectEqual(colors.awake, colorFor(body, colors));

    body.asleep = true;
    try testing.expectEqual(colors.asleep, colorFor(body, colors));

    body.kind = .static;
    try testing.expectEqual(colors.static, colorFor(body, colors));

    body.settled = true;
    try testing.expectEqual(colors.settled, colorFor(body, colors));

    body.kind = .sensor;
    try testing.expectEqual(colors.sensor, colorFor(body, colors));
}
