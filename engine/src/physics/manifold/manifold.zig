//! Contact manifolds: what a plane group is, and the storage reduction fills.
//!
//! The narrowphase produces one contact per surface voxel; they are coalesced
//! per body pair and per contact plane before the solver sees any of them.
//!
//!   manifold  the types: a plane group, the frame's storage, the counts
//!   reduce    the grouping, and emitting one manifold per plane
//!   select    which points of an oversized group reach the solver
//!   Cache     impulses carried from one frame to the next
//!
//! `Manifolds.points` is the contact list every phase after reduction reads:
//! `island.build` groups it, `solver` solves it, `Cache.capture` records it.
//!
//! Reduction runs on the calling thread, over the merged contact list, so what
//! the solver is given cannot depend on how generation fanned out; see AGENTS.md
//! invariant 8.
//!
//! Allocation: `Manifolds.reserve` sizes every buffer from `config.budget`, so
//! `reduce` neither allocates nor fails. Manifolds and points past those budgets
//! are dropped and counted, per AGENTS.md invariant 4.
//!
//! Thread safety: single-threaded.
const std = @import("std");
const config = @import("../../core/config.zig");
const math = @import("../../core/math.zig");
const Body = @import("../../voxel/Body.zig");
const Contact = @import("../narrowphase/Contact.zig");

const Vec3 = math.Vec3;

pub const reduce_mod = @import("reduce.zig");
pub const select = @import("select.zig");
pub const Cache = @import("Cache.zig");

pub const reduce = reduce_mod.reduce;

/// Points one contact plane may contribute to the solve.
pub const max_manifold_points: u32 = 4;

/// Contact planes one body pair may hold. Its remaining contacts pass through
/// unreduced.
pub const max_planes_per_pair: usize = 32;

/// Marker in `Manifolds.plane_of` for a contact that matched no plane group.
pub const no_plane: u8 = 255;

/// One contact plane while a pair is being grouped.
pub const Plane = struct {
    normal: Vec3,
    offset: f32,
};

/// One shared contact plane between one body pair, and the points kept on it.
pub const Manifold = struct {
    a: Body.Id,
    b: Body.Id,
    /// World normal shared by the group, out of `b` and into `a`.
    normal: Vec3,
    /// Offset of the plane along `normal`, in metres.
    offset: f32,
    /// Index of the group's first point in `Manifolds.points`.
    first: u32,
    /// Points kept, at most `max_manifold_points`.
    count: u32,
    /// Contacts the group held before selection.
    candidates: u32,
};

/// What one `reduce` did.
pub const Reduction = struct {
    manifolds: u32 = 0,
    /// Points handed to the solver, the length of `Manifolds.points`.
    points: u32 = 0,
    /// Of those, points of a group small enough to keep whole.
    unreduced: u32 = 0,
    /// Points seeded from the previous frame's impulses.
    warm_started: u32 = 0,
    /// Plane groups discarded, for exceeding `config.budget.manifolds` or for
    /// having had every one of their points dropped.
    manifolds_dropped: u32 = 0,
    /// Points discarded for exceeding `config.budget.manifold_points`.
    points_dropped: u32 = 0,
};

/// The frame's manifolds, the points they kept, and reduction's scratch.
pub const Manifolds = struct {
    items: std.ArrayList(Manifold) = .empty,
    points: Contact.List = .empty,
    /// Plane group of each raw contact, indexed by its position in the raw
    /// list, or `no_plane`.
    plane_of: std.ArrayList(u8) = .empty,
    /// Raw contact indices of the group being selected from.
    group: std.ArrayList(u32) = .empty,

    pub const empty: Manifolds = .{};

    /// Reserve every buffer `reduce` writes into.
    ///
    /// Errors: `error.OutOfMemory`.
    pub fn reserve(self: *Manifolds, gpa: std.mem.Allocator) !void {
        try self.items.ensureTotalCapacity(gpa, config.budget.manifolds);
        try self.points.ensureTotalCapacity(gpa, config.budget.manifold_points);
        try self.plane_of.ensureTotalCapacity(gpa, config.budget.contacts);
        try self.group.ensureTotalCapacity(gpa, config.budget.contacts);
    }

    pub fn deinit(self: *Manifolds, gpa: std.mem.Allocator) void {
        self.items.deinit(gpa);
        self.points.deinit(gpa);
        self.plane_of.deinit(gpa);
        self.group.deinit(gpa);
        self.* = undefined;
    }
};

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "every manifold module is referenced, so its tests are in the test binary" {
    _ = reduce_mod;
    _ = select;
    _ = Cache;
}

test "reserving sizes every buffer reduction writes into" {
    const gpa = testing.allocator;
    var m: Manifolds = .empty;
    defer m.deinit(gpa);
    try m.reserve(gpa);

    try testing.expect(m.items.capacity >= config.budget.manifolds);
    try testing.expect(m.points.capacity >= config.budget.manifold_points);
    try testing.expect(m.plane_of.capacity >= config.budget.contacts);
    try testing.expect(m.group.capacity >= config.budget.contacts);
}
