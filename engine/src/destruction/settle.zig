//! Converting settled rubble back into static geometry.
//!
//! A sleeping body that has rested on static geometry for `config.settle_time`
//! becomes static, so it leaves the solver, leaves the island partition, and
//! stops being a first body for pair finding.
//!
//! Each converted body gets `Body.settled`, which keeps the collapse phase from
//! promoting it straight back to dynamic; see AGENTS.md invariant 17. It is not
//! marked dirty, since its voxels have not changed, but its mass properties are
//! recomputed in place.
//!
//! Sleepers overlapping a body that just settled are woken to earn a fresh
//! support verdict, so a heap settles upwards a layer at a time. A sleeper
//! already resting on static geometry is left alone; its verdict cannot
//! change.
//!
//! Complexity: O(slots), plus O(slots) per body settled.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const config = @import("core").constants;
const rubble = @import("rubble.zig");
const Body = @import("physics").Body;
const Stats = @import("core").Stats;
const World = @import("physics").World;
const Scratch = @import("scratch.zig");

/// Convert every sleeping, statically supported body that has waited out
/// `config.settle_time` back into static geometry.
pub fn bodies(world: *World, stats: *Stats) void {
    for (0..world.bodies.slotCount()) |slot| {
        const body = world.bodies.atSlot(slot) orelse continue;
        if (body.kind != .dynamic or !body.asleep) continue;
        if (!body.rests_on_static) continue;
        if (body.settle_timer < config.settle_time) continue;

        const box = (body.worldAabb() orelse continue).expand(rubble.merge_reach);
        body.kind = .static;
        body.settled = true;
        body.recomputeMass();
        stats.bodies_settled += 1;
        wakeOverlapping(world, box, slot);
    }
}

/// Wake every sleeping dynamic body whose bounds meet `box`, except slot
/// `except` and except those already resting on static geometry.
fn wakeOverlapping(world: *World, box: Body.Aabb, except: usize) void {
    for (0..world.bodies.slotCount()) |slot| {
        if (slot == except) continue;
        const other = world.bodies.atSlot(slot) orelse continue;
        if (other.kind != .dynamic or !other.asleep) continue;
        if (other.rests_on_static) continue;
        const other_box = other.worldAabb() orelse continue;
        if (!box.overlaps(other_box)) continue;
        other.wake();
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const material = @import("voxel").material;
const math = @import("core").math;
const edit = @import("damage.zig");

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;
