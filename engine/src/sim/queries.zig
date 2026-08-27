//! `World`'s wrappers around the CPU spatial queries.
//!
//! Each one asserts the world is not mid-step, rebuilds the broadphase tree if
//! the world changed since it was last built, and hands off to
//! `physics/query/`, which holds the full contract for every entry point.
//!
//! `World` re-exports these as its own methods, so a caller passes neither the
//! registry nor the tree.
//!
//! # When a query is legal
//!
//! Never inside a `World.step` phase; each of these asserts it. Call one from
//! the game's `input` hook, from the entity update hook, or anywhere else
//! between steps. See AGENTS.md invariant 18.
//!
//! Units: metres, world space. Allocation: none. Errors: none.
//!
//! Thread safety: none.
const std = @import("std");
const index = @import("index.zig");
const math = @import("../core/math.zig");
const query = @import("../physics/query/query.zig");
const Body = @import("../voxel/Body.zig");
const World = @import("World.zig");

const Vec3 = math.Vec3;

/// Nearest hit along `ray`. See `physics/query/raycast.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn raycast(world: *World, ray: query.Ray, filter: query.Filter) ?query.Hit {
    std.debug.assert(!world.in_step);
    index.ensure(world);
    return query.raycast(&world.bodies, &world.bvh, ray, filter);
}

/// Every body along `ray`, nearest first, into `out`. See
/// `physics/query/raycast.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn raycastAll(
    world: *World,
    ray: query.Ray,
    filter: query.Filter,
    out: []query.Hit,
) query.Results(query.Hit) {
    std.debug.assert(!world.in_step);
    index.ensure(world);
    return query.raycastAll(&world.bodies, &world.bvh, ray, filter, out);
}

/// First time of impact of `shape` swept along `dir`. See
/// `physics/query/sweep.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn sweep(
    world: *World,
    shape: query.Shape,
    origin: Vec3,
    dir: Vec3,
    max_distance: f32,
    filter: query.Filter,
) ?query.Hit {
    std.debug.assert(!world.in_step);
    index.ensure(world);
    return query.sweep(&world.bodies, &world.bvh, shape, origin, dir, max_distance, filter);
}

/// Every body inside `box`, into `out`. See `physics/query/overlap.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn overlapAabb(
    world: *World,
    box: Body.Aabb,
    filter: query.Filter,
    out: []query.Overlap,
) query.Results(query.Overlap) {
    std.debug.assert(!world.in_step);
    index.ensure(world);
    return query.overlapAabb(&world.bodies, &world.bvh, box, filter, out);
}

/// Every body inside the sphere at `center`, into `out`. See
/// `physics/query/overlap.zig`.
///
/// Illegal inside a `step` phase, and asserts it.
pub fn overlapSphere(
    world: *World,
    center: Vec3,
    radius: f32,
    filter: query.Filter,
    out: []query.Overlap,
) query.Results(query.Overlap) {
    std.debug.assert(!world.in_step);
    index.ensure(world);
    return query.overlapSphere(&world.bodies, &world.bvh, center, radius, filter, out);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const config = @import("../core/config.zig");
const material = @import("../voxel/material.zig");
const edit = @import("../voxel/edit.zig");

const IVec3 = math.IVec3;

test "a query after a carve sees the world the carve left" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const id = try w.addBody(.static);
    {
        const body = w.get(id).?;
        _ = try edit.fillBox(w.gpa, body, IVec3.zero, IVec3.init(9, 9, 9), material.concrete);
        try body.refresh(w.gpa);
        body.dirty = false;
    }
    _ = try w.step();

    const ray: query.Ray = .{ .origin = Vec3.init(-5, 0.55, 0.55), .dir = Vec3.init(1, 0, 0) };
    try testing.expect(w.raycast(ray, .{}) != null);

    _ = w.carveSphere(Vec3.init(0.55, 0.55, 0.55), 5.0);
    try testing.expect(w.raycast(ray, .{}) == null);
}

test "a query ignores the body it was told to and respects layers" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const near = try World.testAddCube(&w, .static, Vec3.init(0, 1, 0));
    const far = try World.testAddCube(&w, .static, Vec3.init(3, 1, 0));
    w.get(near).?.layer = 0b01;
    w.get(far).?.layer = 0b10;

    const ray: query.Ray = .{ .origin = Vec3.init(-10, 1, 0), .dir = Vec3.init(1, 0, 0) };
    try testing.expect(w.raycast(ray, .{}).?.body.eql(near));
    try testing.expect(w.raycast(ray, .{ .ignore = near }).?.body.eql(far));
    try testing.expect(w.raycast(ray, .{ .mask = 0b10 }).?.body.eql(far));
}

test "overlapSphere finds what a carve would reach" {
    var w = try World.init(testing.allocator);
    defer w.deinit();
    const id = try World.testAddCube(&w, .static, Vec3.init(0, 1, 0));
    _ = try w.step();

    var out: [4]query.Overlap = undefined;
    const res = w.overlapSphere(Vec3.init(0, 1, 0), 0.2, .{}, &out);
    try testing.expectEqual(@as(usize, 1), res.items.len);
    try testing.expect(res.items[0].body.eql(id));
    try testing.expect(res.items[0].voxels > 0);
}
