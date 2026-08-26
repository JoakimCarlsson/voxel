//! A grenade: a point that flies under gravity and carves a sphere where it
//! stops.
//!
//! Units: metres, seconds, metres per second. `step` advances one fixed
//! simulation step, so its `dt` is always `config.dt` and the flight is
//! frame-rate independent.
//!
//! A projectile is an entity with no body, and nothing renders it: what is
//! visible is the crater.
//!
//! Its path is swept with `World.raycast` rather than sampled at the end of each
//! step, which is what keeps a fast grenade from passing through a thin wall.
//! That is legal from the entity update hook; see
//! `engine/src/physics/query.zig`.
//!
//! Allocation: none. Thread safety: none.
const v = @import("voxel");

const Vec3 = v.math.Vec3;

const Projectile = @This();

/// Launch speed along the aim direction, in metres per second.
pub const launch_speed: f32 = 18.0;

/// Radius of the carve it leaves, in metres.
pub const blast_radius: f32 = 0.6;

/// Seconds from launch to detonation, if it hits nothing first.
pub const fuse: f32 = 2.5;

/// Seconds between launches while the key is held.
pub const launch_interval: f32 = 0.5;

/// Velocity in world metres per second, integrated under `config.gravity`.
vel: Vec3,

/// Seconds of fuse left. Detonates at zero.
life: f32 = fuse,

/// Radius of the carve, in metres.
radius: f32 = blast_radius,

/// Advance one fixed step, carving if the fuse ran out or the path ran into
/// solid voxels.
///
///   pos:   the entity's world position in metres, moved in place
///   world: carved on detonation, which wakes and dirties what it touches
///   dt:    the fixed step, `config.dt`
///
/// Returns whether it detonated, which is the caller's cue to destroy the
/// entity. Detonation carves at the point reached, which for an impact is the
/// impact point rather than wherever the step happened to land.
///
/// The whole step is raycast, not just its endpoint. At `launch_speed` a
/// grenade crosses three voxels per step, so testing only where it landed let
/// it fly through any wall thinner than that. Never allocates.
pub fn step(self: *Projectile, pos: *Vec3, world: *v.World, dt: f32) bool {
    self.life -= dt;
    if (self.life <= 0) {
        _ = world.carveSphere(pos.*, self.radius);
        return true;
    }

    self.vel.y += v.config.gravity * dt;
    const travel = self.vel.scale(dt);
    const distance = travel.len();

    if (distance > 0) {
        if (world.raycast(
            .{ .origin = pos.*, .dir = travel.scale(1.0 / distance), .max_distance = distance },
            .{},
        )) |hit| {
            pos.* = hit.point;
            _ = world.carveSphere(hit.point, self.radius);
            return true;
        }
    }

    pos.* = pos.add(travel);
    return false;
}

// -- tests -------------------------------------------------------------------

const std = @import("std");
const testing = std.testing;

/// A world holding one static concrete slab spanning voxels [0, 9] on every
/// axis, with its centre of mass at the origin.
fn slabWorld(world: *v.World) !v.Body.Id {
    const id = try world.addBody(.static);
    const body = world.get(id).?;
    _ = try v.edit.fillBox(world.gpa, body, v.math.IVec3.init(0, 0, 0), v.math.IVec3.init(9, 9, 9), v.material.concrete);
    try body.refresh(world.gpa);
    return id;
}

test "a grenade detonates on the fuse and carves where it ran out" {
    var world = try v.World.init(testing.allocator);
    defer world.deinit();
    const id = try slabWorld(&world);

    var pos = world.get(id).?.voxelCenterWorld(v.math.IVec3.init(5, 5, 5));
    var p: Projectile = .{ .vel = Vec3.zero, .life = v.config.dt };
    try testing.expect(p.step(&pos, &world, v.config.dt));
    try testing.expect(!world.get(id).?.grid.isSolid(v.math.IVec3.init(5, 5, 5)));
}

test "a grenade detonates on the first solid voxel it flies into" {
    var world = try v.World.init(testing.allocator);
    defer world.deinit();
    const id = try slabWorld(&world);

    const target = world.get(id).?.voxelCenterWorld(v.math.IVec3.init(5, 5, 9));
    var pos = target.add(Vec3.init(0, 0, 2));
    var p: Projectile = .{ .vel = Vec3.init(0, 0, -launch_speed) };

    var steps: u32 = 0;
    while (!p.step(&pos, &world, v.config.dt)) : (steps += 1) {
        try testing.expect(steps < 100);
    }
    try testing.expect(p.life > 0);
    try testing.expect(!world.get(id).?.grid.isSolid(v.math.IVec3.init(5, 5, 9)));
    try testing.expect(world.get(id).?.grid.isSolid(v.math.IVec3.init(5, 5, 0)));
}

test "a grenade in open space flies until its fuse runs out" {
    var world = try v.World.init(testing.allocator);
    defer world.deinit();

    var pos = Vec3.init(0, 40, 0);
    var p: Projectile = .{ .vel = Vec3.init(0, 0, -launch_speed) };
    var steps: u32 = 0;
    while (!p.step(&pos, &world, v.config.dt)) : (steps += 1) {
        try testing.expect(steps < 1000);
    }
    try testing.expectApproxEqAbs(fuse, @as(f32, @floatFromInt(steps + 1)) * v.config.dt, 2 * v.config.dt);
    try testing.expect(pos.z < -10);
}
