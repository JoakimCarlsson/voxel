//! Absorbing each group of adjacent sleeping rubble into its largest member.
//!
//! The largest member of a group -- ties to the lowest slot -- keeps the body
//! and its handle. Every other member's voxels are resampled into it and the
//! member is destroyed, so the group becomes one body without losing a voxel.
//!
//! # Momentum
//!
//! Each input's linear and angular momentum is sampled before it is destroyed
//! and summed about the target's centre of mass, so the merged body carries the
//! motion the whole group had. A merge neither injects nor loses momentum.
//!
//! # After the merge
//!
//! The target is left dirty, stays asleep, restarts its settle timer, and rests
//! on static geometry only if every input did. No other body is woken, because
//! every voxel the group held survives in the target.
//!
//! A member whose voxels do not resample connectedly is left alone; see
//! `resample.zig`.
//!
//! Groups beyond `config.max_merges_per_frame` are left for a later frame and
//! counted in `Stats.merges_deferred`, which is not an error.
//!
//! Errors: `error.OutOfMemory` from resampling or from growing the merged grid.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const config = @import("core").constants;
const math = @import("core").math;
const resample = @import("resample.zig");
const rubble = @import("rubble.zig");
const Body = @import("physics").Body;
const Stats = @import("core").Stats;
const World = @import("physics").World;
const Scratch = @import("scratch.zig");

const Vec3 = math.Vec3;

/// One input's contribution to a merge, sampled before it is destroyed.
const Momentum = struct {
    /// Kilograms.
    mass: f32,
    /// Linear momentum in kg m/s, world space.
    linear: Vec3,
    /// Angular momentum about this body's own centre of mass, in kg m^2/s,
    /// world space. Zero where the inertia tensor cannot be inverted.
    spin: Vec3,
    /// World position of that centre of mass, in metres.
    pos: Vec3,

    fn of(body: *const Body) Momentum {
        const spin = if (body.invInertiaWorld().inverse()) |inertia|
            inertia.mulVec(body.omega)
        else
            Vec3.zero;
        return .{
            .mass = body.mass,
            .linear = body.vel.scale(body.mass),
            .spin = spin,
            .pos = body.pos,
        };
    }
};

/// Merge each group of adjacent sleeping rubble into its largest member.
pub fn all(world: *World, scratch: *Scratch, stats: *Stats) !void {
    try rubble.collect(world, scratch);
    rubble.group(scratch.rubble.items);

    var done: u32 = 0;
    for (0..scratch.rubble.items.len) |i| {
        if (rubble.root(scratch.rubble.items, @intCast(i)) != i) continue;
        if (!rubble.hasSibling(scratch.rubble.items, @intCast(i))) continue;
        if (done >= config.max_merges_per_frame) {
            stats.merges_deferred += 1;
            continue;
        }
        try one(world, scratch, @intCast(i), stats);
        done += 1;
    }
}

/// Absorb every other member of group `root` into its largest member.
fn one(world: *World, scratch: *Scratch, root: u32, stats: *Stats) !void {
    var target_at: u32 = root;
    for (scratch.rubble.items, 0..) |c, i| {
        if (rubble.root(scratch.rubble.items, @intCast(i)) != root) continue;
        if (c.voxels > scratch.rubble.items[target_at].voxels) target_at = @intCast(i);
    }

    const target_id = scratch.rubble.items[target_at].id;
    const start = Momentum.of(world.bodies.get(target_id).?);
    var linear = start.linear;
    var spin = start.spin;
    var rests_on_static = world.bodies.get(target_id).?.rests_on_static;
    var absorbed: u32 = 0;

    for (scratch.rubble.items, 0..) |c, i| {
        if (i == target_at) continue;
        if (rubble.root(scratch.rubble.items, @intCast(i)) != root) continue;

        const source = world.bodies.get(c.id) orelse continue;
        if (!try resample.into(world, scratch, world.bodies.get(target_id).?, source)) continue;

        const share = Momentum.of(source);
        const target = world.bodies.get(target_id).?;
        for (scratch.resampled.items) |v| _ = try target.grid.set(world.gpa, v.coord, v.mat);

        rests_on_static = rests_on_static and source.rests_on_static;
        world.removeBody(c.id);

        linear = linear.add(share.linear);
        spin = spin.add(share.spin).add(share.pos.sub(start.pos).cross(share.linear));
        absorbed += 1;
    }

    if (absorbed == 0) return;

    const target = world.bodies.get(target_id).?;
    target.dirty = true;
    target.recomputeMass();
    target.vel = if (target.mass > 0) linear.scale(1.0 / target.mass) else .zero;
    target.omega = target.invInertiaWorld().mulVec(spin);
    target.asleep = true;
    target.sleep_timer = config.sleep_time;
    target.settle_timer = 0;
    target.rests_on_static = rests_on_static;
    stats.bodies_merged += absorbed;
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("voxel").material;
const edit = @import("damage.zig");

const IVec3 = math.IVec3;
