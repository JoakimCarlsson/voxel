//! Contact generation: voxels against voxels, on the CPU.
//!
//! There is no GJK, no EPA, no convex decomposition and no hull generation,
//! because the voxels already *are* the collision shape. That is the whole
//! reason a voxel-native solver beats bolting a general-purpose engine on: a
//! fragment that broke off two milliseconds ago needs no shape conversion
//! before it can collide.
//!
//! The approximation in use: a surface voxel of the moving body is treated as a
//! sphere of radius `voxel_size/2` at its centre, tested against the other
//! body's occupancy grid. Penetration is measured to the nearest *exposed* face
//! of the occupied voxel it landed in, which is what keeps a voxel from being
//! pushed sideways out of a wall it is resting on top of.
const std = @import("std");
const config = @import("../config.zig");
const math = @import("../math.zig");
const profile = @import("../core/profile.zig");
const Body = @import("../voxel/Body.zig");

const Vec3 = math.Vec3;
const IVec3 = math.IVec3;

/// The ground plane at y = 0 is not a body. Contacts against it use
/// `Body.Id.none` as the second body.
pub const ground = Body.Id.none;

pub const Contact = struct {
    a: Body.Id,
    b: Body.Id,
    /// The surface voxel of `a` that produced this contact. Part of the contact
    /// identity, so accumulated impulses can be carried over between frames.
    voxel: IVec3,
    /// World-space contact point.
    point: Vec3,
    /// World-space normal, pointing out of `b` and into `a`.
    normal: Vec3,
    /// Anchors from each body's centre of mass to the contact point, stored in
    /// that body's *local* frame. The solver rotates them into world space
    /// every substep and re-derives the separation from them, which is the
    /// whole point of substepping: the constraint tracks the body as it moves
    /// instead of being frozen at the start of the frame.
    /// For ground contacts `anchor_b` is already a world point.
    anchor_a: Vec3,
    anchor_b: Vec3,
    /// Separation at generation time. Negative means penetrating.
    separation: f32,
    /// Accumulated impulses, kept across substeps within a frame.
    normal_impulse: f32 = 0,
    tangent_impulse: [2]f32 = .{ 0, 0 },
};

/// Contacts are stored struct-of-arrays: substepping walks the whole contact
/// set eight times a frame, touching a few fields at a time.
pub const List = std.MultiArrayList(Contact);

pub const Stats = struct {
    generated: u32 = 0,
    /// Contacts that did not fit in the budget. Not an error: a design decision
    /// surfaced as a number, so silent truncation cannot masquerade as success.
    dropped: u32 = 0,
    pairs_tested: u32 = 0,
    /// Contacts that inherited impulses from the previous frame.
    warm_started: u32 = 0,
};

const half = config.voxel_size * 0.5;

/// Contacts are generated slightly before they touch. Two reasons: the solver
/// has a speculative branch that stops motion which *would* close the gap, so
/// nothing tunnels; and a contact that exists a frame early stops the contact
/// set from flickering in and out, which is what prevents a resting body from
/// being kicked awake by its own constraints every few frames.
pub const speculative_margin = config.voxel_size * 0.5;

/// Accumulated impulses, carried from one frame to the next.
///
/// Without this, every frame starts each contact at zero impulse and has to
/// rediscover the resting force from scratch. The residual jitter that leaves
/// behind is small, but it is enough to keep a settled pile permanently awake,
/// which is exactly the failure mode that kills debris performance.
pub const Cache = struct {
    const Key = struct {
        a: u32,
        b: u32,
        vx: i32,
        vy: i32,
        vz: i32,
    };
    const Impulses = struct {
        normal: f32,
        tangent: [2]f32,
    };

    prev: std.AutoHashMapUnmanaged(Key, Impulses) = .empty,

    pub fn deinit(self: *Cache, gpa: std.mem.Allocator) void {
        self.prev.deinit(gpa);
        self.* = undefined;
    }

    fn key(a: Body.Id, b: Body.Id, v: IVec3) Key {
        return .{
            .a = @bitCast(a),
            .b = @bitCast(b),
            .vx = v.x,
            .vy = v.y,
            .vz = v.z,
        };
    }

    fn lookup(self: *const Cache, a: Body.Id, b: Body.Id, v: IVec3) ?Impulses {
        return self.prev.get(key(a, b, v));
    }

    /// Record this frame's solved impulses for the next frame to warm start
    /// from. Contacts that no longer exist simply fall out of the map.
    pub fn capture(self: *Cache, gpa: std.mem.Allocator, list: *const List) !void {
        self.prev.clearRetainingCapacity();
        const slice = list.slice();
        const a_ids = slice.items(.a);
        const b_ids = slice.items(.b);
        const voxels = slice.items(.voxel);
        const normals = slice.items(.normal_impulse);
        const tangents = slice.items(.tangent_impulse);
        for (0..list.len) |i| {
            if (normals[i] == 0 and tangents[i][0] == 0 and tangents[i][1] == 0) continue;
            try self.prev.put(gpa, key(a_ids[i], b_ids[i], voxels[i]), .{
                .normal = normals[i],
                .tangent = tangents[i],
            });
        }
    }
};

/// Signed distance from a world point to a body's voxel surface, plus the
/// direction to push along. Negative separation means penetrating.
///
/// Two cases, and both matter:
///
///  * the point is inside a solid voxel -- measure to the nearest *exposed*
///    face. Pushing out through a face with more solid behind it is how bodies
///    get squeezed through walls.
///  * the point is in empty space next to a solid voxel -- measure the gap.
///    This is what makes contacts exist slightly before they touch, which keeps
///    the contact set stable from frame to frame. Without it a resting body
///    alternates between "no contact, free fall" and "deep penetration, large
///    push-out", and warm starting turns that wobble into a launch.
fn probe(other: *const Body, point: Vec3) ?struct { normal: Vec3, separation: f32 } {
    const local = other.worldToLocal(point).scale(1.0 / config.voxel_size);
    const v = local.floorToI();
    const frac = Vec3.init(
        local.x - @as(f32, @floatFromInt(v.x)),
        local.y - @as(f32, @floatFromInt(v.y)),
        local.z - @as(f32, @floatFromInt(v.z)),
    );
    // Distance from the point to each of the six faces of the voxel it is in,
    // in the neighbour order of `Body.neighbours`.
    const to_face = [6]f32{ frac.x, 1 - frac.x, frac.y, 1 - frac.y, frac.z, 1 - frac.z };

    if (other.grid.isSolid(v)) {
        var best: f32 = std.math.floatMax(f32);
        var best_i: ?usize = null;
        for (Body.neighbours, 0..) |n, i| {
            if (other.grid.isSolid(v.add(n))) continue;
            if (to_face[i] < best) {
                best = to_face[i];
                best_i = i;
            }
        }
        // Fully interior voxel: no exposed face to push out of. Skip rather
        // than inventing a direction.
        const i = best_i orelse return null;
        return .{
            .normal = other.rot.rotate(Body.neighbours[i].toVec3()),
            .separation = -(best * config.voxel_size + half),
        };
    }

    // Empty voxel: look for a solid neighbour and measure the gap to it.
    var best: f32 = std.math.floatMax(f32);
    var best_i: ?usize = null;
    for (Body.neighbours, 0..) |n, i| {
        if (!other.grid.isSolid(v.add(n))) continue;
        if (to_face[i] < best) {
            best = to_face[i];
            best_i = i;
        }
    }
    const i = best_i orelse return null;
    return .{
        // The face of the solid neighbour points back towards this voxel.
        .normal = other.rot.rotate(Body.neighbours[i].toVec3().neg()),
        .separation = best * config.voxel_size - half,
    };
}

/// Generate all contacts for the frame.
///
/// Broadphase is a plain AABB sweep over body pairs. Adequate at this scale and
/// deliberately the first thing to replace: it is O(n^2) in bodies, and a
/// collapse produces bodies by the hundred.
pub fn generate(bodies: *Body.Map, out: *List, cache: *const Cache, gpa: std.mem.Allocator) !Stats {
    const zone = profile.begin(.narrowphase);
    defer zone.end();

    out.clearRetainingCapacity();
    var stats: Stats = .{};

    var it = bodies.iterator();
    while (it.next()) |entry| {
        const a = entry.ptr;
        if (a.kind != .dynamic or a.asleep) continue;
        const a_box = a.worldAabb() orelse continue;

        // Ground plane.
        for (a.surface.items) |v| {
            const p = a.voxelCenterWorld(v);
            const depth = half - p.y;
            if (depth <= -speculative_margin) continue;
            try push(out, gpa, cache, &stats, .{
                .a = entry.id,
                .b = ground,
                .voxel = v,
                .point = p,
                .normal = Vec3.init(0, 1, 0),
                .anchor_a = a.rot.rotateInv(p.sub(a.pos)),
                .anchor_b = p,
                .separation = -depth,
            });
        }

        // Other bodies.
        var it2 = bodies.iterator();
        while (it2.next()) |other_entry| {
            if (other_entry.id.eql(entry.id)) continue;
            const b = other_entry.ptr;
            if (b.kind == .dynamic and b.asleep and a.asleep) continue;
            const b_box = b.worldAabb() orelse continue;
            if (!a_box.overlaps(b_box)) continue;
            stats.pairs_tested += 1;

            for (a.surface.items) |v| {
                const p = a.voxelCenterWorld(v);
                const reach = half + speculative_margin;
                if (p.x < b_box.min.x - reach or p.x > b_box.max.x + reach) continue;
                if (p.y < b_box.min.y - reach or p.y > b_box.max.y + reach) continue;
                if (p.z < b_box.min.z - reach or p.z > b_box.max.z + reach) continue;

                const hit = probe(b, p) orelse continue;
                if (hit.separation >= speculative_margin) continue;
                try push(out, gpa, cache, &stats, .{
                    .a = entry.id,
                    .b = other_entry.id,
                    .voxel = v,
                    .point = p,
                    .normal = hit.normal,
                    .anchor_a = a.rot.rotateInv(p.sub(a.pos)),
                    .anchor_b = b.rot.rotateInv(p.sub(b.pos)),
                    .separation = hit.separation,
                });
            }
        }
    }
    return stats;
}

fn push(out: *List, gpa: std.mem.Allocator, cache: *const Cache, stats: *Stats, c: Contact) !void {
    if (out.len >= config.budget.contacts) {
        stats.dropped += 1;
        return;
    }
    var seeded = c;
    if (cache.lookup(c.a, c.b, c.voxel)) |warm| {
        seeded.normal_impulse = warm.normal;
        seeded.tangent_impulse = warm.tangent;
        stats.warm_started += 1;
    }
    try out.append(gpa, seeded);
    stats.generated += 1;
}

const testing = std.testing;
const Chunk = @import("../voxel/Chunk.zig");
const edit = @import("../voxel/edit.zig");
const material = @import("../voxel/material.zig");

const Fixture = struct {
    pool: Chunk.Pool = .empty,
    bodies: Body.Map = .empty,
    contacts: List = .empty,
    cache: Cache = .{},

    fn deinit(self: *Fixture, gpa: std.mem.Allocator) void {
        var it = self.bodies.iterator();
        while (it.next()) |e| e.ptr.deinit(gpa);
        self.bodies.deinit(gpa);
        self.contacts.deinit(gpa);
        self.cache.deinit(gpa);
        self.pool.deinit(gpa);
    }

    fn addBox(self: *Fixture, gpa: std.mem.Allocator, kind: Body.Kind, lo: IVec3, hi: IVec3) !Body.Id {
        var body = Body.init(&self.pool, kind);
        _ = try edit.fillBox(gpa, &body, lo, hi, material.concrete);
        try body.refresh(gpa);
        return try self.bodies.add(gpa, body);
    }
};

test "a voxel resting below the ground plane generates upward contacts" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(1, 1, 1));
    // Push the box so its bottom layer straddles y = 0.
    f.bodies.get(id).?.pos.y -= config.voxel_size;

    const stats = try generate(&f.bodies, &f.contacts, &f.cache, gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    var penetrating: u32 = 0;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        try testing.expect(c.b.isNone());
        try testing.expect(c.normal.eqlApprox(Vec3.init(0, 1, 0), 1e-6));
        // Contacts are generated up to `speculative_margin` before they touch,
        // so separation may be positive; nothing beyond the margin appears.
        try testing.expect(c.separation < speculative_margin);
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

    const stats = try generate(&f.bodies, &f.contacts, &f.cache, gpa);
    try testing.expectEqual(@as(u32, 0), stats.generated);
}

test "static bodies never act as the moving side" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    const id = try f.addBox(gpa, .static, IVec3.zero, IVec3.init(3, 3, 3));
    f.bodies.get(id).?.pos.y -= 1.0; // deeply below the ground plane

    const stats = try generate(&f.bodies, &f.contacts, &f.cache, gpa);
    try testing.expectEqual(@as(u32, 0), stats.generated);
}

test "a dynamic box resting on a static box gets upward normals" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    // Static slab occupying y in [0, 3].
    _ = try f.addBox(gpa, .static, IVec3.init(0, 0, 0), IVec3.init(9, 3, 9));
    // Dynamic box directly above it, overlapping by a fraction of a voxel.
    const dyn = try f.addBox(gpa, .dynamic, IVec3.init(2, 4, 2), IVec3.init(5, 6, 5));
    f.bodies.get(dyn).?.pos.y -= config.voxel_size * 0.6;

    const stats = try generate(&f.bodies, &f.contacts, &f.cache, gpa);
    try testing.expect(stats.generated > 0);

    const slice = f.contacts.slice();
    var found_up: u32 = 0;
    for (0..f.contacts.len) |i| {
        const c = slice.get(i);
        if (c.b.isNone()) continue;
        // Contacts against the slab must push the box up, not sideways.
        try testing.expect(c.normal.y > 0.9);
        found_up += 1;
    }
    try testing.expect(found_up > 0);
}

test "interior voxels of a thick body produce no contact direction" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    var body = Body.init(&f.pool, .static);
    _ = try edit.fillBox(gpa, &body, IVec3.init(0, 0, 0), IVec3.init(9, 9, 9), material.concrete);
    try body.refresh(gpa);

    // Deep inside the block: every face of the containing voxel is occupied.
    const deep = body.voxelCenterWorld(IVec3.init(5, 5, 5));
    try testing.expect(probe(&body, deep) == null);

    // Just inside the top face: exposed, so it must report an upward normal
    // and negative separation.
    const shallow = body.voxelCenterWorld(IVec3.init(5, 9, 5));
    const hit = probe(&body, shallow).?;
    try testing.expect(hit.normal.y > 0.9);
    try testing.expect(hit.separation < 0);

    // Just above the top face: still an upward normal, but separated.
    const above = body.voxelCenterWorld(IVec3.init(5, 10, 5));
    const gap = probe(&body, above).?;
    try testing.expect(gap.normal.y > 0.9);
    try testing.expect(gap.separation > 0);

    // Far away: nothing at all.
    try testing.expect(probe(&body, Vec3.init(50, 50, 50)) == null);

    body.deinit(gpa);
}

test "contact budget drops rather than failing" {
    const gpa = testing.allocator;
    var f: Fixture = .{};
    defer f.deinit(gpa);

    // A wide slab well below the ground plane: every surface voxel wants a
    // ground contact, far more than a tiny budget allows.
    const id = try f.addBox(gpa, .dynamic, IVec3.zero, IVec3.init(31, 1, 31));
    f.bodies.get(id).?.pos.y -= 0.5;

    var stats: Stats = .{};
    // Fill the list to just under the cap by hand, then generate.
    const cap = config.budget.contacts;
    try f.contacts.ensureTotalCapacity(gpa, cap);
    while (f.contacts.len < cap) {
        f.contacts.appendAssumeCapacity(.{
            .a = id,
            .b = ground,
            .voxel = IVec3.zero,
            .point = .zero,
            .normal = Vec3.init(0, 1, 0),
            .anchor_a = .zero,
            .anchor_b = .zero,
            .separation = -0.01,
        });
    }
    try push(&f.contacts, gpa, &f.cache, &stats, .{
        .a = id,
        .b = ground,
        .voxel = IVec3.zero,
        .point = .zero,
        .normal = Vec3.init(0, 1, 0),
        .anchor_a = .zero,
        .anchor_b = .zero,
        .separation = -0.01,
    });
    try testing.expectEqual(@as(u32, 1), stats.dropped);
    try testing.expectEqual(@as(u32, 0), stats.generated);
    try testing.expectEqual(cap, f.contacts.len);
}
