//! Partition of a frame's contacts into independently solvable islands.
//!
//! An island is a set of dynamic bodies coupled by contacts, together with the
//! contacts between them. No two islands share a body the solver writes to, so
//! solving them in any order, or at the same time on different threads, gives
//! what solving the whole list in list order gives.
//!
//! # Membership
//!
//! A contact joins its two bodies only when both are dynamic; a static body and
//! the ground plane join nothing. A sleeping dynamic body joins, because the
//! solver still applies impulses to it.
//!
//! Every dynamic body is a member of exactly one island, including one with no
//! contacts at all.
//!
//! # Order
//!
//! Islands are numbered by their lowest member slot, members within an island
//! are in slot order, and contacts within an island keep their order in the
//! contact list. All three follow from the inputs alone.
//!
//! Allocation: `build` grows the buffers only when the world holds more bodies
//! or contacts than `reserve` was given.
//!
//! Thread safety: `build` is single-threaded. The topology it produces is
//! read-only afterwards. Solver tasks write `solver_inertia` only at their own
//! island's member slots, so no two tasks touch the same element.
const std = @import("std");
const config = @import("core").constants;
const Contact = @import("../collision/narrowphase/contact.zig");
const profile = @import("core").profile;
const Body = @import("../body/rigid_body.zig");

const Mat3 = @import("core").math.Mat3;

/// One island, as two contiguous runs into the `Set` that owns it.
pub const Island = struct {
    contacts_first: u32 = 0,
    contacts_len: u32 = 0,
    members_first: u32 = 0,
    members_len: u32 = 0,
};

/// Slot marker meaning "no dynamic body here", so it belongs to no island.
const none: u32 = std.math.maxInt(u32);

/// The frame's islands, plus the grouped contact indices and member handles
/// they index into.
///
/// `build` clears and refills it, keeping capacity.
pub const Set = struct {
    islands: std.ArrayList(Island) = .empty,
    /// Contact list indices, grouped by island.
    order: std.ArrayList(u32) = .empty,
    /// Body handles, grouped by island.
    members: std.ArrayList(Body.Id) = .empty,
    /// Union-find parent per body slot.
    parent: std.ArrayList(u32) = .empty,
    /// Island index per body slot, `none` for a slot holding no dynamic body.
    slot_island: std.ArrayList(u32) = .empty,
    /// World inverse inertia per dynamic body slot, refreshed by the solver.
    solver_inertia: std.ArrayList(Mat3) = .empty,

    pub const empty: Set = .{};

    /// Reserve for `config.budget.bodies` bodies and `config.budget.contacts`
    /// contacts, so `build` does not allocate at those sizes.
    ///
    /// Errors: `error.OutOfMemory`.
    pub fn reserve(self: *Set, gpa: std.mem.Allocator) !void {
        try self.islands.ensureTotalCapacity(gpa, config.budget.bodies);
        try self.order.ensureTotalCapacity(gpa, config.budget.contacts);
        try self.members.ensureTotalCapacity(gpa, config.budget.bodies);
        try self.parent.ensureTotalCapacity(gpa, config.budget.bodies);
        try self.slot_island.ensureTotalCapacity(gpa, config.budget.bodies);
        try self.solver_inertia.ensureTotalCapacity(gpa, config.budget.bodies);
    }

    pub fn deinit(self: *Set, gpa: std.mem.Allocator) void {
        self.islands.deinit(gpa);
        self.order.deinit(gpa);
        self.members.deinit(gpa);
        self.parent.deinit(gpa);
        self.slot_island.deinit(gpa);
        self.solver_inertia.deinit(gpa);
        self.* = undefined;
    }

    /// Number of islands.
    pub fn count(self: *const Set) usize {
        return self.islands.items.len;
    }

    /// Contact list indices belonging to island `i`, in list order.
    pub fn contactsOf(self: *const Set, i: usize) []const u32 {
        const isl = self.islands.items[i];
        return self.order.items[isl.contacts_first..][0..isl.contacts_len];
    }

    /// Handles of the dynamic bodies belonging to island `i`, in slot order.
    pub fn membersOf(self: *const Set, i: usize) []const Body.Id {
        const isl = self.islands.items[i];
        return self.members.items[isl.members_first..][0..isl.members_len];
    }

    /// Contacts in the largest island. Zero when there are no islands.
    pub fn largest(self: *const Set) u32 {
        var best: u32 = 0;
        for (self.islands.items) |isl| best = @max(best, isl.contacts_len);
        return best;
    }

    fn find(self: *Set, slot: u32) u32 {
        var i = slot;
        while (self.parent.items[i] != i) {
            self.parent.items[i] = self.parent.items[self.parent.items[i]];
            i = self.parent.items[i];
        }
        return i;
    }

    fn join(self: *Set, a: u32, b: u32) void {
        const ra = self.find(a);
        const rb = self.find(b);
        if (ra == rb) return;
        if (ra < rb) self.parent.items[rb] = ra else self.parent.items[ra] = rb;
    }
};

/// Partition `list` into islands over `bodies`.
///
///   set:    cleared and refilled; capacity is retained
///   bodies: every body in the world
///   list:   this frame's manifold points, from `collision/manifold/reduce.zig`
///
/// Counts `islands` and `island_contacts_max`.
///
/// Errors: `error.OutOfMemory`, only past the sizes given to `Set.reserve`.
///
/// Complexity: O(bodies + contacts), near-linear in the union-find.
pub fn build(set: *Set, gpa: std.mem.Allocator, bodies: *Body.Map, list: *const Contact.List) !void {
    const zone = profile.begin(.islands);
    defer zone.end();

    const slots = bodies.slotCount();
    set.islands.clearRetainingCapacity();
    set.order.clearRetainingCapacity();
    set.members.clearRetainingCapacity();
    try set.parent.resize(gpa, slots);
    try set.slot_island.resize(gpa, slots);
    try set.solver_inertia.resize(gpa, slots);
    for (set.parent.items, set.slot_island.items, 0..) |*p, *isl, i| {
        p.* = @intCast(i);
        isl.* = none;
    }

    const slice = list.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);

    for (0..list.len) |i| {
        if (b_ids[i].isNone()) continue;
        const b = bodies.get(b_ids[i]) orelse continue;
        if (b.kind != .dynamic) continue;
        set.join(a_ids[i].index, b_ids[i].index);
    }

    for (0..slots) |i| {
        const body = bodies.atSlot(i) orelse continue;
        if (body.kind != .dynamic) continue;
        const root = set.find(@intCast(i));
        if (set.slot_island.items[root] != none) continue;
        set.slot_island.items[root] = @intCast(set.islands.items.len);
        try set.islands.append(gpa, .{});
    }

    for (0..slots) |i| {
        const body = bodies.atSlot(i) orelse continue;
        if (body.kind != .dynamic) continue;
        const isl = set.slot_island.items[set.find(@intCast(i))];
        set.slot_island.items[i] = isl;
        set.islands.items[isl].members_len += 1;
    }

    for (0..list.len) |i| {
        const isl = set.slot_island.items[a_ids[i].index];
        if (isl == none) continue;
        set.islands.items[isl].contacts_len += 1;
    }

    var contact_at: u32 = 0;
    var member_at: u32 = 0;
    for (set.islands.items) |*isl| {
        isl.contacts_first = contact_at;
        isl.members_first = member_at;
        contact_at += isl.contacts_len;
        member_at += isl.members_len;
        isl.contacts_len = 0;
        isl.members_len = 0;
    }

    try set.order.resize(gpa, contact_at);
    try set.members.resize(gpa, member_at);

    for (0..slots) |i| {
        const body = bodies.atSlot(i) orelse continue;
        if (body.kind != .dynamic) continue;
        const isl = &set.islands.items[set.slot_island.items[i]];
        set.members.items[isl.members_first + isl.members_len] = bodies.idAt(i);
        isl.members_len += 1;
    }

    for (0..list.len) |i| {
        const index = set.slot_island.items[a_ids[i].index];
        if (index == none) continue;
        const isl = &set.islands.items[index];
        set.order.items[isl.contacts_first + isl.contacts_len] = @intCast(i);
        isl.contacts_len += 1;
    }

    profile.count(.islands, set.count());
    profile.count(.island_contacts_max, set.largest());
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("core").math;
const Chunk = @import("voxel").Chunk;
const material = @import("voxel").material;

const IVec3 = math.IVec3;
const Vec3 = math.Vec3;

const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    list: Contact.List = .empty,
    set: Set = .empty,

    fn deinit(self: *Fixture, gpa: std.mem.Allocator) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(gpa);
        self.bodies.deinit(gpa);
        self.list.deinit(gpa);
        self.set.deinit(gpa);
        self.pool.deinit(gpa);
    }

    fn addBox(self: *Fixture, gpa: std.mem.Allocator, kind: Body.Kind, at: Vec3) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try body.fillBox(gpa, IVec3.zero, IVec3.init(1, 1, 1), material.concrete);
        try body.refresh(gpa);
        body.pos = at;
        return try self.bodies.add(gpa, body);
    }

    fn touch(self: *Fixture, gpa: std.mem.Allocator, a: Body.Id, b: Body.Id) !void {
        try self.list.append(gpa, .{
            .a = a,
            .b = b,
            .id = .{ .a = a, .b = b, .face = 3, .voxel = IVec3.zero },
            .point = Vec3.zero,
            .normal = Vec3.init(0, 1, 0),
            .anchor_a = Vec3.zero,
            .anchor_b = Vec3.zero,
            .separation = 0,
            .friction = 0,
            .restitution = 0,
            .approach_velocity = 0,
        });
    }

    fn islandOf(self: *Fixture, id: Body.Id) u32 {
        return self.set.slot_island.items[id.index];
    }
};

test "bodies with no contacts are each their own island" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const a = try f.addBox(gpa, .dynamic, Vec3.init(0, 4, 0));
    const b = try f.addBox(gpa, .dynamic, Vec3.init(4, 4, 0));

    try build(&f.set, gpa, &f.bodies, &f.list);

    try testing.expectEqual(@as(usize, 2), f.set.count());
    try testing.expect(f.islandOf(a) != f.islandOf(b));
    try testing.expectEqual(@as(usize, 1), f.set.membersOf(f.islandOf(a)).len);
}

test "a contact between two dynamic bodies merges their islands" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const a = try f.addBox(gpa, .dynamic, Vec3.init(0, 4, 0));
    const b = try f.addBox(gpa, .dynamic, Vec3.init(0, 4.2, 0));
    const c = try f.addBox(gpa, .dynamic, Vec3.init(9, 4, 0));
    try f.touch(gpa, a, b);

    try build(&f.set, gpa, &f.bodies, &f.list);

    try testing.expectEqual(@as(usize, 2), f.set.count());
    try testing.expectEqual(f.islandOf(a), f.islandOf(b));
    try testing.expect(f.islandOf(c) != f.islandOf(a));
    try testing.expectEqual(@as(usize, 2), f.set.membersOf(f.islandOf(a)).len);
    try testing.expectEqual(@as(usize, 1), f.set.contactsOf(f.islandOf(a)).len);
}

test "the ground and a static body do not merge islands" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const floor = try f.addBox(gpa, .static, Vec3.zero);
    const a = try f.addBox(gpa, .dynamic, Vec3.init(0, 4, 0));
    const b = try f.addBox(gpa, .dynamic, Vec3.init(4, 4, 0));
    try f.touch(gpa, a, floor);
    try f.touch(gpa, b, floor);
    try f.touch(gpa, a, Contact.ground);
    try f.touch(gpa, b, Contact.ground);

    try build(&f.set, gpa, &f.bodies, &f.list);

    try testing.expectEqual(@as(usize, 2), f.set.count());
    try testing.expect(f.islandOf(a) != f.islandOf(b));
    try testing.expectEqual(@as(usize, 2), f.set.contactsOf(f.islandOf(a)).len);
}

test "a chain of contacts becomes one island" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    var ids: [6]Body.Id = undefined;
    for (&ids, 0..) |*id, i| {
        id.* = try f.addBox(gpa, .dynamic, Vec3.init(0, 1 + @as(f32, @floatFromInt(i)) * 0.2, 0));
    }
    for (ids[0 .. ids.len - 1], ids[1..]) |lo, hi| try f.touch(gpa, hi, lo);

    try build(&f.set, gpa, &f.bodies, &f.list);

    try testing.expectEqual(@as(usize, 1), f.set.count());
    try testing.expectEqual(@as(usize, 6), f.set.membersOf(0).len);
    try testing.expectEqual(@as(u32, 5), f.set.largest());
}

test "every contact and every dynamic body lands in exactly one island" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const a = try f.addBox(gpa, .dynamic, Vec3.init(0, 4, 0));
    const b = try f.addBox(gpa, .dynamic, Vec3.init(0, 4.2, 0));
    _ = try f.addBox(gpa, .static, Vec3.zero);
    const c = try f.addBox(gpa, .dynamic, Vec3.init(9, 4, 0));
    try f.touch(gpa, a, b);
    try f.touch(gpa, b, a);
    try f.touch(gpa, c, Contact.ground);

    try build(&f.set, gpa, &f.bodies, &f.list);

    var seen_contacts: usize = 0;
    var seen_members: usize = 0;
    for (0..f.set.count()) |i| {
        seen_contacts += f.set.contactsOf(i).len;
        seen_members += f.set.membersOf(i).len;
    }
    try testing.expectEqual(f.list.len, seen_contacts);
    try testing.expectEqual(@as(usize, 3), seen_members);
}

test "contacts keep their list order within an island" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const a = try f.addBox(gpa, .dynamic, Vec3.init(0, 4, 0));
    const b = try f.addBox(gpa, .dynamic, Vec3.init(0, 4.2, 0));
    for (0..4) |_| {
        try f.touch(gpa, a, b);
        try f.touch(gpa, b, a);
    }

    try build(&f.set, gpa, &f.bodies, &f.list);

    const order = f.set.contactsOf(0);
    try testing.expectEqual(@as(usize, 8), order.len);
    for (order, 0..) |index, i| try testing.expectEqual(@as(u32, @intCast(i)), index);
}
