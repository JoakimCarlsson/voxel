//! Contact generation between voxel bodies.
//!
//! Produces the contact list `collision/manifold/reduce.zig` coalesces and `solver/`
//! consumes. Collision is voxel against voxel; see `probe.zig`.
//!
//!   Contact    one contact point, the list, and how one is appended
//!   probe      the voxel-against-voxel test and the voxel support function
//!   ground     contacts against the infinite plane at y = 0
//!   parallel   the same generation, spread over worker tasks
//!
//! # Pairs
//!
//! `collision/broadphase/pairs.zig` decides who is tested against whom: only dynamic,
//! awake bodies act as the first body, and every other body but a `.sensor` is
//! offered as the second, so dynamic-dynamic pairs generate in both directions
//! and produce two sets of contact points.
//!
//! # Cost
//!
//! Each candidate pair costs one pass over the first body's surface voxels, each
//! rejected against the second body's world box grown by the pair's reach before
//! it is probed.
//!
//! # Warm starting
//!
//! Every contact comes out cold. Reduction warm starts the points that reach
//! the solver; see `collision/manifold/cache.zig`.
//!
//! Units: metres and seconds. Allocation: only to grow the caller's list.
//!
//! Thread safety: `generate` is single-threaded. `parallel.generate` reads the
//! bodies from several threads, and each task writes only its own part.
const std = @import("std");
const config = @import("core").constants;
const material = @import("voxel").material;
const pairs = @import("../broadphase/pairs.zig");
const profile = @import("core").profile;
const Body = @import("../../body/rigid_body.zig");
const Bvh = @import("../broadphase/bvh.zig");

pub const Contact = @import("contact.zig");
pub const probe = @import("probe.zig");
pub const ground = @import("ground.zig");
pub const parallel = @import("parallel.zig");

pub const List = Contact.List;
pub const Stats = Contact.Stats;
pub const speculative_margin = probe.speculative_margin;
pub const voxelExtent = probe.voxelExtent;
pub const generateParallel = parallel.generateParallel;

/// Per-worker contact storage `generateParallel` writes into. See `parallel.zig`.
pub const Scratch = parallel.Scratch;

/// Build the frame's contact list.
///
///   bodies: every body in the world; surface lists and bounds must be current
///   tree:   the broadphase over those bodies, at their current pose
///   out:    cleared and refilled; capacity is retained
///   gpa:    grows `out` if its capacity was not preallocated
///
/// Returns counts including how many contacts were dropped for exceeding
/// `config.budget.contacts`, which is a budget decision rather than an error.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
///
/// Complexity: O(awake bodies * log bodies) pair tests, plus O(surface voxels)
/// per overlapping pair.
pub fn generate(
    bodies: *Body.Map,
    tree: *const Bvh,
    out: *List,
    gpa: std.mem.Allocator,
) !Stats {
    const zone = profile.begin(.narrowphase);
    defer zone.end();

    out.clearRetainingCapacity();
    var stats: Stats = .{};
    try generateSlots(bodies, tree, out, gpa, config.budget.contacts, 0, bodies.slotCount(), &stats);
    return stats;
}

/// Append the contacts of every first body in slot range `[from, to)`.
///
///   limit: contacts `out` may hold before the rest are counted as dropped
///
/// Reads every body and writes only `out` and `stats`, so two calls over
/// disjoint ranges, writing to different lists, may run at the same time.
///
/// Errors: `error.OutOfMemory` only when `out` needs to grow.
pub fn generateSlots(
    bodies: *Body.Map,
    tree: *const Bvh,
    out: *List,
    gpa: std.mem.Allocator,
    limit: usize,
    from: usize,
    to: usize,
    stats: *Stats,
) !void {
    var buf: pairs.CandidateBuf = undefined;
    for (from..to) |slot| {
        const a = bodies.atSlot(slot) orelse continue;
        if (!pairs.firstBody(a)) continue;
        const a_box = a.worldAabb() orelse continue;
        const a_id = bodies.idAt(slot);

        try ground.groundContacts(out, gpa, stats, limit, a_id, a);

        var it = pairs.Candidates.against(bodies, tree, a_id, a, a_box, &buf);
        while (it.next()) |entry| {
            stats.pairs_tested += 1;
            try pairContacts(out, gpa, stats, limit, a_id, a, entry);
        }
    }
}

/// Append the contacts of first body `a` against one candidate.
///
/// Every surface voxel of `a` is rejected against the candidate's world box
/// grown by the pair's reach before it is probed, so a pair whose boxes barely
/// touch costs one comparison per voxel and no grid descent.
fn pairContacts(
    out: *List,
    gpa: std.mem.Allocator,
    stats: *Stats,
    limit: usize,
    a_id: Body.Id,
    a: *const Body,
    entry: pairs.Candidates.Entry,
) !void {
    const b = entry.body;
    const b_box = entry.box;
    const extents = probe.axisExtents(a, b);
    const reach = @max(extents[0], @max(extents[1], extents[2])) + probe.speculative_margin;

    for (a.surface.items) |v| {
        const p = a.voxelCenterWorld(v);
        if (p.x < b_box.min.x - reach or p.x > b_box.max.x + reach) continue;
        if (p.y < b_box.min.y - reach or p.y > b_box.max.y + reach) continue;
        if (p.z < b_box.min.z - reach or p.z > b_box.max.z + reach) continue;

        const hit = probe.probe(b, p) orelse continue;
        const separation = hit.distance - extents[hit.face >> 1];
        if (separation >= probe.speculative_margin) continue;
        const pair = a.grid.at(v);
        try Contact.push(out, gpa, stats, limit, .{
            .a = a_id,
            .b = entry.id,
            .id = Contact.identity(a_id, entry.id, b, hit.face, p),
            .point = p,
            .normal = hit.normal,
            .anchor_a = a.rot.rotateInv(p.sub(a.pos)),
            .anchor_b = b.rot.rotateInv(p.sub(b.pos)),
            .separation = separation,
            .friction = material.contact.friction(pair, hit.material),
            .restitution = material.contact.restitution(pair, hit.material),
            .approach_velocity = a.velocityAt(p).sub(b.velocityAt(p)).dot(hit.normal),
        });
    }
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const math = @import("core").math;
const Chunk = @import("voxel").Chunk;

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// A world of bodies drawing from one pool, with the tree generation needs.
/// `collision/manifold/reduce.zig`'s tests build on it to reduce a generated list.
pub const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    contacts: List = .empty,
    tree: Bvh = .{},

    pub fn deinit(self: *Fixture, gpa: std.mem.Allocator) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(gpa);
        self.bodies.deinit(gpa);
        self.contacts.deinit(gpa);
        self.tree.deinit(gpa);
        self.pool.deinit(gpa);
    }

    /// Index the bodies as they are now, then generate their contacts.
    pub fn run(self: *Fixture, gpa: std.mem.Allocator) !Stats {
        try self.tree.reserve(gpa);
        self.tree.clear();
        var it = self.bodies.iterator();
        while (it.next()) |e| {
            const box = e.ptr.worldAabb() orelse continue;
            self.tree.add(box, e.id.index);
        }
        _ = self.tree.build();
        return generate(&self.bodies, &self.tree, &self.contacts, gpa);
    }

    pub fn addBox(self: *Fixture, gpa: std.mem.Allocator, kind: Body.Kind, lo: IVec3, hi: IVec3) !Body.Id {
        return self.addBoxOf(gpa, kind, lo, hi, material.concrete);
    }

    pub fn addBoxOf(
        self: *Fixture,
        gpa: std.mem.Allocator,
        kind: Body.Kind,
        lo: IVec3,
        hi: IVec3,
        mat: u8,
    ) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try body.fillBox(gpa, lo, hi, mat);
        try body.refresh(gpa);
        return try self.bodies.add(gpa, body);
    }
};

/// The `(a, b)` pairs an all-pairs scan in slot order would hand the
/// narrowphase, appended to `out`.
fn scanPairs(f: *Fixture, out: *std.ArrayList([2]Body.Id), gpa: std.mem.Allocator) !void {
    for (0..f.bodies.slotCount()) |slot| {
        const a = f.bodies.atSlot(slot) orelse continue;
        if (!pairs.firstBody(a)) continue;
        const a_box = a.worldAabb() orelse continue;
        const a_id = f.bodies.idAt(slot);

        var it = f.bodies.iterator();
        while (it.next()) |e| {
            if (e.id.eql(a_id)) continue;
            const b = e.ptr;
            if (b.kind == .sensor) continue;
            if (b.kind == .dynamic and b.asleep and a.asleep) continue;
            const b_box = b.worldAabb() orelse continue;
            if (!a_box.overlaps(b_box)) continue;
            try out.append(gpa, .{ a_id, e.id });
        }
    }
}

test "the tree broadphase hands over the pairs an all-pairs scan would, in order" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.addBox(gpa, .static, IVec3.init(-4, -2, -4), IVec3.init(12, -1, 12));
    var i: i32 = 0;
    while (i < 6) : (i += 1) {
        const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(2, 2, 2));
        const body = f.bodies.get(id).?;
        body.pos = Vec3.init(@as(f32, @floatFromInt(i)) * 0.22, 0.05, 0.03);
    }
    const sensor = try f.addBox(gpa, .sensor, IVec3.zero, IVec3.init(2, 2, 2));
    f.bodies.get(sensor).?.pos = Vec3.init(0.3, 0.05, 0.03);

    var expected: std.ArrayList([2]Body.Id) = .empty;
    defer expected.deinit(gpa);
    try scanPairs(&f, &expected, gpa);
    try testing.expect(expected.items.len > 6);

    _ = try f.run(gpa);

    var seen: std.ArrayList([2]Body.Id) = .empty;
    defer seen.deinit(gpa);
    const slice = f.contacts.slice();
    for (0..f.contacts.len) |c| {
        const contact = slice.get(c);
        if (contact.b.isNone()) continue;
        const pair: [2]Body.Id = .{ contact.a, contact.b };
        if (seen.items.len > 0 and std.meta.eql(seen.items[seen.items.len - 1], pair)) continue;
        try seen.append(gpa, pair);
    }

    var at: usize = 0;
    for (expected.items) |pair| {
        if (at < seen.items.len and std.meta.eql(seen.items[at], pair)) at += 1;
    }
    try testing.expectEqual(seen.items.len, at);
}

test "a voxel resting below the ground plane generates upward contacts" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    f.bodies.get(id).?.pos.y -= config.voxel_size;

    const stats = try f.run(gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    var penetrating: u32 = 0;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        try testing.expect(c.b.isNone());
        try testing.expect(c.normal.eqlApprox(Vec3.init(0, 1, 0), 1e-6));
        try testing.expect(c.separation < probe.speculative_margin);
        if (c.separation < 0) penetrating += 1;
    }
    try testing.expect(penetrating > 0);
}

test "a box clear of the ground generates nothing" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    f.bodies.get(id).?.pos.y += 10;

    const stats = try f.run(gpa);
    try testing.expectEqual(@as(u32, 0), stats.generated);
}

test "static bodies never act as the moving side" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .static, IVec3.zero, IVec3.init(3, 3, 3));
    f.bodies.get(id).?.pos.y -= 1.0;

    const stats = try f.run(gpa);
    try testing.expectEqual(@as(u32, 0), stats.generated);
}

test "a dynamic box resting on a static box gets upward normals" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    _ = try f.addBox(gpa, .static, IVec3.init(0, 0, 0), IVec3.init(9, 3, 9));
    const dyn = try f.addBox(gpa, .dynamic, IVec3.init(2, 4, 2), IVec3.init(5, 6, 5));
    f.bodies.get(dyn).?.pos.y -= config.voxel_size * 0.6;

    const stats = try f.run(gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    var found_up: u32 = 0;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        if (c.b.isNone()) continue;
        try testing.expect(c.normal.y > 0.9);
        found_up += 1;
    }
    try testing.expect(found_up > 0);
}

test "the contact budget drops rather than failing" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(31, 1, 31));
    f.bodies.get(id).?.pos.y -= 0.5;

    const cap = config.budget.contacts;
    try f.contacts.ensureTotalCapacity(gpa, cap);
    const filler = Contact.synthetic(id, Contact.ground, IVec3.zero, Vec3.zero, Vec3.init(0, 1, 0), -0.01);
    while (f.contacts.len < cap) f.contacts.appendAssumeCapacity(filler);

    var stats: Stats = .{};
    try Contact.push(&f.contacts, gpa, &stats, cap, filler);
    try testing.expectEqual(@as(u32, 1), stats.dropped);
    try testing.expectEqual(@as(u32, 0), stats.generated);
    try testing.expectEqual(cap, f.contacts.len);
}

test "a ground contact carries the body's own coefficients" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBoxOf(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1), material.wood);
    f.bodies.get(id).?.pos.y -= config.voxel_size;

    const stats = try f.run(gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    const wood = material.get(material.wood).contact;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        try testing.expect(c.b.isNone());
        try testing.expectEqual(wood.friction, c.friction);
        try testing.expectEqual(wood.restitution, c.restitution);
    }
}

test "a contact between two materials carries the combined pair" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const floor = try f.addBoxOf(gpa, .static, IVec3.init(-2, -2, -2), IVec3.init(4, -1, 4), material.wood);
    f.bodies.get(floor).?.pos.y += 1.0;

    const box = try f.addBoxOf(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1), material.concrete);
    f.bodies.get(box).?.pos = Vec3.init(0.1, 1.0 - config.voxel_size * 1.5, 0.1);

    const stats = try f.run(gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    var count: u32 = 0;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        if (c.b.isNone()) continue;
        count += 1;
        try testing.expectEqual(material.contact.friction(material.concrete, material.wood), c.friction);
        try testing.expectEqual(material.contact.restitution(material.concrete, material.wood), c.restitution);
    }
    try testing.expect(count > 0);
}
