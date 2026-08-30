//! What the frame's contacts said about what is holding each body up.
//!
//! The debris phase converts a sleeping body to static geometry only when
//! everything under it is already static. This is where that verdict is
//! decided.
//!
//! Only contacts holding the body up count, per `support_normal_min`; a body
//! merely touched from above or from the side is still supported by whatever is
//! under it.
//!
//! A sleeping body keeps the verdict it earned while awake, because pair finding
//! makes no contacts for it.
//!
//! Errors: `error.OutOfMemory`, only past the reserved body budget.
//!
//! Complexity: O(slots + contacts).
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const World = @import("physics").World;
const Scratch = @import("scratch.zig");

/// Smallest upward component of a contact normal that counts as holding a body
/// up, dimensionless. cos(60 degrees).
const support_normal_min: f32 = 0.5;

/// What the frame's contacts said about one body's support. Indexed by slot.
pub const Support = enum(u8) {
    /// Nothing held this body up this frame. Never settles.
    none,
    /// Every supporting contact was against static geometry or the ground
    /// plane. May settle.
    static_only,
    /// At least one supporting contact was against another dynamic body. Never
    /// settles.
    has_dynamic,
};

/// Refresh `Body.rests_on_static` for every awake dynamic body.
pub fn update(world: *World, scratch: *Scratch) !void {
    scratch.support.clearRetainingCapacity();
    try scratch.support.appendNTimes(world.gpa, .none, world.bodies.slotCount());

    const slice = world.manifolds.points.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const normals = slice.items(.normal);
    for (0..world.manifolds.points.len) |i| {
        if (normals[i].y <= support_normal_min) continue;
        const state = &scratch.support.items[a_ids[i].index];
        if (state.* == .has_dynamic) continue;
        const b = b_ids[i];
        const against_static = b.isNone() or if (world.bodies.get(b)) |body| body.kind == .static else true;
        state.* = if (against_static) .static_only else .has_dynamic;
    }

    for (scratch.support.items, 0..) |state, slot| {
        const body = world.bodies.atSlot(slot) orelse continue;
        if (body.kind != .dynamic or body.asleep) continue;
        body.rests_on_static = state == .static_only;
    }
}
