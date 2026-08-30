//! The spatial index phase: keeping `World.bvh` describing the current poses.
//!
//! One BVH over every body's world bounding box serves the narrowphase's pair
//! finding and every CPU query.
//!
//! # When it is rebuilt
//!
//! Unconditionally at the index phase of each `step`, and again on the first
//! query after the world changed. `step`, `World.addBody`, `World.removeBody`
//! and `World.carveSphere` all mark it stale themselves; a voxel edit applied
//! straight to a `*Body` through `voxel/edit.zig` does not, because `World` is
//! never told, so follow one with `invalidate`. See AGENTS.md invariant 21.
//!
//! Reading `World.bvh` inside a phase before the index phase gets the previous
//! frame's tree.
//!
//! The build is serial and never allocates: `Bvh.reserve` took both budgets in
//! `World.init`. It is byte-identical for a given set of bodies, whatever the
//! frame's worker count.
//!
//! Thread safety: `rebuild` mutates and runs on the thread that owns the frame.
const std = @import("std");
const Bvh = @import("../collision/broadphase/bvh.zig");
const World = @import("world.zig");

/// Rebuild `world.bvh` over every body that has solid voxels, in slot order.
pub fn rebuild(world: *World) Bvh.Stats {
    world.bvh.clear();
    var it = world.bodies.iterator();
    while (it.next()) |e| {
        const box = e.ptr.worldAabb() orelse continue;
        world.bvh.add(box, e.id.index);
    }
    world.index_stale = false;
    return world.bvh.build();
}

/// Mark `world.bvh` as no longer describing the world.
pub fn invalidate(world: *World) void {
    world.index_stale = true;
}

/// Rebuild `world.bvh` if anything has changed since it was last built.
pub fn ensure(world: *World) void {
    if (world.index_stale) _ = rebuild(world);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const config = @import("core").constants;
const material = @import("voxel").material;
const math = @import("core").math;

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;
