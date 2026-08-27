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
const config = @import("../../core/config.zig");
const math = @import("../../core/math.zig");
const resample = @import("resample.zig");
const rubble = @import("rubble.zig");
const Body = @import("../../voxel/Body.zig");
const Stats = @import("../Stats.zig");
const World = @import("../World.zig");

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
pub fn all(world: *World, stats: *Stats) !void {
    try rubble.collect(world);
    rubble.group(world.rubble.items);

    var done: u32 = 0;
    for (0..world.rubble.items.len) |i| {
        if (rubble.root(world.rubble.items, @intCast(i)) != i) continue;
        if (!rubble.hasSibling(world.rubble.items, @intCast(i))) continue;
        if (done >= config.max_merges_per_frame) {
            stats.merges_deferred += 1;
            continue;
        }
        try one(world, @intCast(i), stats);
        done += 1;
    }
}

/// Absorb every other member of group `root` into its largest member.
fn one(world: *World, root: u32, stats: *Stats) !void {
    var target_at: u32 = root;
    for (world.rubble.items, 0..) |c, i| {
        if (rubble.root(world.rubble.items, @intCast(i)) != root) continue;
        if (c.voxels > world.rubble.items[target_at].voxels) target_at = @intCast(i);
    }

    const target_id = world.rubble.items[target_at].id;
    const start = Momentum.of(world.bodies.get(target_id).?);
    var linear = start.linear;
    var spin = start.spin;
    var rests_on_static = world.bodies.get(target_id).?.rests_on_static;
    var absorbed: u32 = 0;

    for (world.rubble.items, 0..) |c, i| {
        if (i == target_at) continue;
        if (rubble.root(world.rubble.items, @intCast(i)) != root) continue;

        const source = world.bodies.get(c.id) orelse continue;
        if (!try resample.into(world, world.bodies.get(target_id).?, source)) continue;

        const share = Momentum.of(source);
        const target = world.bodies.get(target_id).?;
        for (world.resampled.items) |v| _ = try target.grid.set(world.gpa, v.coord, v.mat);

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
const material = @import("../../voxel/material.zig");
const edit = @import("../../voxel/edit.zig");

const IVec3 = math.IVec3;

test "adjacent sleeping rubble merges into the largest member" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try World.testAddBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1, 0), material.concrete);
    World.testForceAsleep(&w, big, true);
    World.testForceAsleep(&w, small, true);

    const before = w.get(big).?.mass + w.get(small).?.mass;
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 1), stats.bodies_merged);
    try testing.expectEqual(@as(u32, 0), stats.merges_deferred);
    try testing.expect(w.get(small) == null);

    const merged = w.get(big).?;
    try testing.expectEqual(@as(u64, 63), merged.grid.solid);
    try testing.expect(merged.asleep);
    try testing.expectApproxEqAbs(before, merged.mass, material.physical.density(material.concrete) * config.voxelVolume());
}

test "a merged body does not come apart again" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try World.testAddBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1, 0), material.concrete);
    World.testForceAsleep(&w, big, true);
    World.testForceAsleep(&w, small, true);
    _ = try w.step();

    for (0..30) |_| {
        const stats = try w.step();
        try testing.expectEqual(@as(u32, 0), stats.splits);
        try testing.expectEqual(@as(u32, 0), stats.fragments_created);
        try testing.expectEqual(@as(u32, 1), stats.bodies);
    }
    try testing.expect(w.get(big) != null);
}

test "rubble touching only at a corner does not merge" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try World.testAddBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, 1, 0), material.concrete);
    const small = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, 1.35, 0), material.concrete);
    World.testForceAsleep(&w, big, true);
    World.testForceAsleep(&w, small, true);

    const stats = try w.step();

    try testing.expectEqual(@as(u32, 0), stats.bodies_merged);
    try testing.expect(w.get(small) != null);
}

test "a body too large for its material's rubble threshold never merges" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const big = try World.testAddBlock(&w, IVec3.init(4, 4, 4), Vec3.init(0, 1, 0), material.concrete);
    const small = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.45, 1, 0), material.concrete);
    World.testForceAsleep(&w, big, true);
    World.testForceAsleep(&w, small, true);

    try testing.expect(w.get(big).?.grid.solid > material.fracture.rubbleThreshold(material.concrete));
    const stats = try w.step();

    try testing.expectEqual(@as(u32, 0), stats.bodies_merged);
    try testing.expect(w.get(small) != null);
}

test "merging beyond the per-frame budget is deferred, not dropped" {
    var w = try World.init(testing.allocator);
    defer w.deinit();

    const groups = config.max_merges_per_frame + 2;
    var pairs: [config.max_merges_per_frame + 2]Body.Id = undefined;
    for (0..groups) |i| {
        const y = 1.0 + @as(f32, @floatFromInt(i));
        pairs[i] = try World.testAddBlock(&w, IVec3.init(3, 2, 2), Vec3.init(0, y, 0), material.concrete);
        const other = try World.testAddBlock(&w, IVec3.init(2, 2, 2), Vec3.init(0.35, y, 0), material.concrete);
        World.testForceAsleep(&w, pairs[i], true);
        World.testForceAsleep(&w, other, true);
    }

    const first = try w.step();
    try testing.expectEqual(config.max_merges_per_frame, first.bodies_merged);
    try testing.expectEqual(@as(u32, 2), first.merges_deferred);

    const second = try w.step();
    try testing.expectEqual(@as(u32, 2), second.bodies_merged);
    try testing.expectEqual(@as(u32, 0), second.merges_deferred);
    try testing.expectEqual(@as(u32, groups), w.bodies.count());
}
