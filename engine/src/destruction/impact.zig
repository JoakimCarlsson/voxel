//! The impact phase: turning the solve's contact impulses into voxel damage,
//! and the broken material into rubble.
//!
//! A collision the solver resolved as an impulse also breaks the material it
//! acted on, where that impulse exceeded what the material can carry. Both
//! sides of a contact are tested against their own material, so one collision
//! can shatter glass and leave the steel it hit intact.
//!
//! # The failure test
//!
//! Per manifold point, in list order:
//!
//!   - contacts closing slower than `config.impact_speed_min` are skipped
//!     outright, so a resting or sliding contact never damages anything, however
//!     much load it carries; see AGENTS.md invariant 26
//!   - `force` is the point's peak normal impulse over `config.dt`, in newtons;
//!     the peak, because the solve's relax pass drives the accumulated impulse
//!     back to zero at a contact the frame ends separating
//!   - `capacity` is the voxel's `material.physical.strength` -- a load in units
//!     of the weight of one voxel of the same material -- converted to newtons
//!   - the blow then spreads over the lattice as
//!     `force / (1 + (r/config.impact_stress_radius)^2)`, and every voxel it
//!     reaches is failed against the capacity of its own material, so a crater
//!     is only a sphere where the material is uniform and a strong voxel stands
//!     in the middle of a hole blown through a weak one
//!
//! # Rubble
//!
//! Broken material is not deleted, it is thrown. Each crater is split into
//! octants about its own centre and each octant becomes a rubble body of its
//! own, through `fracture.detach`, so it keeps the material it was made of and
//! the place it was standing in. Splitting into octants rather than detaching
//! one ball of material is what makes the debris read as shards.
//!
//! An octant smaller than its material's `fracture.min_fragment_voxels` is dust
//! instead, exactly as a collapse fragment that small would be, and is deleted
//! and counted in `Stats.dust_voxels`. So is one refused for budget. Either way
//! the voxels leave the surface: a budget decides whether they become a body,
//! never whether the hole appears.
//!
//! A chunk leaves with the velocity of the body it broke off, taken at its own
//! centre of mass, plus `config.impact_debris_kick` of the contact's closing
//! speed along the contact normal. Momentum is therefore not conserved across an
//! impact: the impulse that shattered the material also threw it, and the solve
//! does not track that.
//!
//! Rubble is left dirty, so the next frame's collapse relabels it and an octant
//! that came away in two disconnected pieces becomes two bodies. It is ordinary
//! debris from that point on: it falls, sleeps, and the debris phase merges it
//! into its neighbours.
//!
//! # Where it sits in the frame
//!
//! After the solve and the warm-start capture, before the debris phase. It
//! reads the impulses the solve accumulated, so it cannot run earlier; it wakes
//! every body it damages, which is what keeps the debris phase -- which only
//! merges and settles sleeping bodies -- off them.
//!
//! # What it writes
//!
//! On a body it damages: voxels, `Body.dirty` and `Body.wake`, and nothing else.
//! It never touches that body's velocity or transform: the contact impulse has
//! already slowed the impacting body this frame, and breaking the material only
//! removes what was holding it up. The next frame's collapse is the first thing
//! to see the damage; see AGENTS.md invariants 7 and 25.
//!
//! Damaged bodies are left dirty rather than refreshed, as the merge step leaves
//! its target. The rubble it creates is refreshed before the phase returns.
//!
//! Kinematic and sensor bodies are never damaged: collapse does not relabel
//! them, so voxels broken off one would never come apart.
//!
//! Errors: `error.OutOfMemory`, growing a rubble body's grid. Sites past
//! `config.budget.impacts` and rubble past `config.budget.impact_debris` are
//! counted rather than performed; see AGENTS.md invariant 4.
//!
//! Complexity: O(manifold points), plus the crater volume of each site.
//!
//! Thread safety: runs on the thread that owns the frame.
const std = @import("std");
const config = @import("core").constants;
const fracture = @import("fracture.zig");
const material = @import("voxel").material;
const math = @import("core").math;
const profile = @import("core").profile;
const voxel_edit = @import("voxel").edit;
const Body = @import("physics").Body;
const Scratch = @import("scratch.zig");
const Stats = @import("core").Stats;
const World = @import("physics").World;

const Vec3 = math.Vec3;

/// Octants one crater is split into, which is what makes its debris read as
/// shards rather than as one ball of material.
const octants: usize = 8;

/// Break voxels wherever this frame's solved contacts exceeded their material,
/// and throw what comes off as rubble.
///
/// Errors: `error.OutOfMemory`.
pub fn run(world: *World, scratch: *Scratch, stats: *Stats) !void {
    const zone = profile.begin(.impact);
    defer zone.end();

    const slice = world.manifolds.points.slice();
    const a_ids = slice.items(.a);
    const b_ids = slice.items(.b);
    const points = slice.items(.point);
    const normals = slice.items(.normal);
    const approach = slice.items(.approach_velocity);
    const impulses = slice.items(.peak_normal_impulse);

    for (0..world.manifolds.points.len) |i| {
        const closing = -approach[i];
        if (closing < config.impact_speed_min) continue;
        const force = impulses[i] / config.dt;
        if (force <= 0) continue;

        const n = normals[i];
        const on_b = points[i].sub(n.scale(config.voxel_size));
        try damageSide(world, scratch, a_ids[i], points[i], .{ .force = force, .closing = closing, .push = n }, stats);
        try damageSide(world, scratch, b_ids[i], on_b, .{ .force = force, .closing = closing, .push = n.neg() }, stats);
    }
}

/// What one contact does to one of the two bodies it touches.
const Blow = struct {
    /// Normal force the contact carried, in newtons.
    force: f32,
    /// Closing speed of the contact, in m/s, greater than zero.
    closing: f32,
    /// Unit direction this side's material is driven along.
    push: Vec3,
};

/// Break a sphere of `body` off at `at` if the voxel there fails under `blow`.
///
/// A handle that resolves to nothing -- the ground plane included -- and a body
/// of a kind collapse does not relabel are both no-ops. A site counts only when
/// it actually took a voxel away, so `impact_voxels` is never zero over a
/// non-zero `impact_sites`.
///
/// Errors: `error.OutOfMemory`.
fn damageSide(
    world: *World,
    scratch: *Scratch,
    id: Body.Id,
    at: Vec3,
    blow: Blow,
    stats: *Stats,
) !void {
    const body = world.bodies.get(id) orelse return;
    if (body.kind == .kinematic or body.kind == .sensor) return;

    const hit = body.worldToVoxel(at);
    const cap = capacity(body.grid.at(hit));
    if (cap <= 0 or blow.force <= cap) return;

    if (stats.impact_sites >= config.budget.impacts) {
        stats.impacts_dropped += 1;
        return;
    }

    const centre = voxel_edit.voxelCenter(hit);
    voxel_edit.sphereVoxels(&body.grid, centre, reach(blow.force, cap), &scratch.crater);
    keepFailed(body, centre, blow.force, &scratch.crater);
    if (scratch.crater.items.len == 0) return;

    stats.impact_sites += 1;
    stats.impact_voxels += @intCast(scratch.crater.items.len);
    body.wake();

    for (0..octants) |o| {
        gather(scratch, centre, o);
        if (scratch.chunk.items.len == 0) continue;
        try shed(world, scratch, id, blow, stats);
    }
}

/// Fill `scratch.chunk` with the voxels of `scratch.crater` lying in octant `o`
/// of the crater centred at `centre`, in the body's local space.
fn gather(scratch: *Scratch, centre: Vec3, o: usize) void {
    scratch.chunk.clearRetainingCapacity();
    for (scratch.crater.items) |v| {
        const d = voxel_edit.voxelCenter(v).sub(centre);
        const which: usize = @as(usize, @intFromBool(d.x >= 0)) |
            (@as(usize, @intFromBool(d.y >= 0)) << 1) |
            (@as(usize, @intFromBool(d.z >= 0)) << 2);
        if (which == o) scratch.chunk.appendAssumeCapacity(v);
    }
}

/// Turn `scratch.chunk` into a rubble body, or delete it as dust where it is too
/// small for its material or there is no budget left for a body.
///
/// Errors: `error.OutOfMemory`.
fn shed(world: *World, scratch: *Scratch, id: Body.Id, blow: Blow, stats: *Stats) !void {
    const body = world.bodies.get(id).?;
    const count: u32 = @intCast(scratch.chunk.items.len);

    const too_small = count < fracture.dustThreshold(&body.grid, scratch.chunk.items);
    const no_room = stats.debris_created >= config.budget.impact_debris or
        world.dynamicCount() >= config.budget.fragments;

    if (too_small or no_room) {
        for (scratch.chunk.items) |v| _ = body.grid.clear(v);
        body.dirty = true;
        stats.dust_voxels += count;
        if (no_room and !too_small) stats.debris_dropped += 1;
        return;
    }

    const rubble_id = try fracture.detach(world, id, scratch.chunk.items);
    const rubble = world.bodies.get(rubble_id).?;
    rubble.vel = rubble.vel.add(blow.push.scale(blow.closing * config.impact_debris_kick));
    rubble.dirty = true;
    stats.debris_created += 1;
}

/// Force one voxel of material `mat` carries before it fails, in newtons.
///
/// `material.physical.strength` is a load in units of the weight of one voxel of
/// the same material, so this is that multiple of that weight. Zero for air, for
/// an unknown index, and for anything the table gives no strength.
fn capacity(mat: u8) f32 {
    const weight = material.physical.density(mat) * config.voxelVolume() * @abs(config.gravity);
    return material.physical.strength(mat) * weight;
}

/// Stress the blow still exerts `r` metres from where it landed, in newtons.
///
/// A contact's force acts on the voxel it landed on and spreads from there, so
/// what reaches a voxel further out is divided by the area the blow has fanned
/// into: `force / (1 + (r/config.impact_stress_radius)^2)`, which is `force` at
/// the point of impact and half of it one `impact_stress_radius` away.
fn stressAt(force: f32, r: f32) f32 {
    const t = r / config.impact_stress_radius;
    return force / (1.0 + t * t);
}

/// Distance at which `force` has spread thin enough for a voxel of capacity
/// `cap` to survive, in metres.
///
/// The blow can break nothing past this, so it bounds the lattice the phase has
/// to look at. Derived from the capacity of the voxel actually struck, and at
/// least half a voxel so the struck voxel is always in range; clamped to
/// `config.impact_radius_max`, which is what bounds the cost of a site.
fn reach(force: f32, cap: f32) f32 {
    const r = config.impact_stress_radius * @sqrt(@max(force / cap - 1.0, 0));
    return @min(@max(r, config.voxel_size * 0.5), config.impact_radius_max);
}

/// Drop from `crater` every voxel that survives the blow.
///
/// `reach` bounds how far the blow can break anything at all, but what it takes
/// away is decided voxel by voxel: each is failed against the capacity of *its
/// own* material at the stress that reaches it. A steel lintel therefore stands
/// in the middle of a hole blown through the glass around it, and a crater is
/// only a sphere where the material is uniform.
fn keepFailed(body: *const Body, centre: Vec3, force: f32, crater: *std.ArrayList(math.IVec3)) void {
    var kept: usize = 0;
    for (crater.items) |v| {
        const r = voxel_edit.voxelCenter(v).sub(centre).len();
        if (stressAt(force, r) <= capacity(body.grid.at(v))) continue;
        crater.items[kept] = v;
        kept += 1;
    }
    crater.shrinkRetainingCapacity(kept);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;
const Contact = @import("physics").Contact;
const IVec3 = math.IVec3;

/// A solved manifold point against the ground plane, ready for the phase.
///
///   at:      world point the contact acted on
///   closing: closing speed in m/s, > 0
///   impulse: peak normal impulse the solve reached, in N.s
fn solved(id: Body.Id, at: Vec3, closing: f32, impulse: f32) Contact {
    var c = Contact.synthetic(id, Contact.ground, IVec3.zero, at, Vec3.init(0, 1, 0), -0.01);
    c.approach_velocity = -closing;
    c.peak_normal_impulse = impulse;
    return c;
}

/// Add one refreshed box body of `mat` filling `[0, hi]` to `w`.
///
/// Takes the world by pointer: a `World` holding a body cannot be copied; see
/// AGENTS.md invariant 9.
fn addBox(w: *World, kind: Body.Kind, hi: i32, mat: u8) !Body.Id {
    const id = try w.addBody(kind);
    const body = w.bodies.get(id).?;
    _ = try body.fillBox(w.gpa, IVec3.zero, IVec3.init(hi, hi, hi), mat);
    try body.refresh(w.gpa);
    return id;
}

/// Impulse whose force is `times` the capacity of one voxel of `mat`, in N.s.
fn impulseFor(mat: u8, times: f32) f32 {
    return capacity(mat) * times * config.dt;
}

test "a contact above the material's capacity breaks it and one below does not" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .static, 9, material.concrete);
    const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(4, 9, 4));

    var weak: Stats = .{};
    try w.manifolds.points.append(gpa, solved(id, at, 5, impulseFor(material.concrete, 0.5)));
    try run(&w, &scratch, &weak);
    try testing.expectEqual(@as(u32, 0), weak.impact_sites);
    try testing.expectEqual(@as(u32, 0), weak.impact_voxels);
    try testing.expect(!w.bodies.get(id).?.dirty);

    w.manifolds.points.clearRetainingCapacity();
    var hard: Stats = .{};
    try w.manifolds.points.append(gpa, solved(id, at, 5, impulseFor(material.concrete, 3)));
    try run(&w, &scratch, &hard);
    try testing.expectEqual(@as(u32, 1), hard.impact_sites);
    try testing.expect(hard.impact_voxels > 0);
    try testing.expect(w.bodies.get(id).?.dirty);
}

test "a contact closing slower than the threshold breaks nothing however hard it pushes" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .static, 9, material.concrete);
    const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(4, 9, 4));

    var stats: Stats = .{};
    const slow = config.impact_speed_min * 0.5;
    try w.manifolds.points.append(gpa, solved(id, at, slow, impulseFor(material.concrete, 100)));
    try run(&w, &scratch, &stats);

    try testing.expectEqual(@as(u32, 0), stats.impact_sites);
    try testing.expect(!w.bodies.get(id).?.dirty);
}

test "the same impact shatters glass and leaves steel intact" {
    const gpa = testing.allocator;
    const impulse = impulseFor(material.glass, 4);

    for ([_]u8{ material.glass, material.steel }) |mat| {
        var w = try World.init(gpa);
        defer w.deinit();
        var scratch = try Scratch.init(gpa);
        defer scratch.deinit(gpa);
        const id = try addBox(&w, .static, 9, mat);
        const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(4, 9, 4));

        var stats: Stats = .{};
        try w.manifolds.points.append(gpa, solved(id, at, 5, impulse));
        try run(&w, &scratch, &stats);

        if (mat == material.glass) {
            try testing.expect(stats.impact_voxels > 0);
        } else {
            try testing.expectEqual(@as(u32, 0), stats.impact_voxels);
        }
    }
}

test "sites past the budget are counted rather than carved" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .static, 9, material.concrete);
    const body = w.bodies.get(id).?;

    const over: u32 = 8;
    const impulse = impulseFor(material.concrete, 1.02);
    var pushed: u32 = 0;
    while (pushed < config.budget.impacts + over) : (pushed += 1) {
        const v: i32 = @intCast(pushed);
        const coord = IVec3.init(@mod(v, 10), @mod(@divFloor(v, 10), 10), @divFloor(v, 100));
        try w.manifolds.points.append(gpa, solved(id, body.voxelCenterWorld(coord), 5, impulse));
    }

    var stats: Stats = .{};
    try run(&w, &scratch, &stats);
    try testing.expectEqual(config.budget.impacts, stats.impact_sites);
    try testing.expectEqual(over, stats.impacts_dropped);
}

test "the phase writes voxels only, never a velocity or a transform" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .dynamic, 9, material.concrete);
    const body = w.bodies.get(id).?;
    body.vel = Vec3.init(1, -7, 0.5);
    body.omega = Vec3.init(0.2, 0, -0.3);
    const before = .{ .pos = body.pos, .rot = body.rot, .vel = body.vel, .omega = body.omega };

    var stats: Stats = .{};
    const at = body.voxelCenterWorld(IVec3.init(4, 0, 4));
    try w.manifolds.points.append(gpa, solved(id, at, 7, impulseFor(material.concrete, 3)));
    try run(&w, &scratch, &stats);

    const after = w.bodies.get(id).?;
    try testing.expect(stats.impact_voxels > 0);
    try testing.expectEqual(before.pos, after.pos);
    try testing.expectEqual(before.rot, after.rot);
    try testing.expectEqual(before.vel, after.vel);
    try testing.expectEqual(before.omega, after.omega);
}

test "a damaged body is woken, and a kinematic one is never damaged" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .dynamic, 9, material.concrete);
    const body = w.bodies.get(id).?;
    body.asleep = true;
    body.settled = true;

    const kin_id = try addBox(&w, .kinematic, 4, material.concrete);

    var stats: Stats = .{};
    const impulse = impulseFor(material.concrete, 3);
    const on_body = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(4, 0, 4));
    const on_kin = w.bodies.get(kin_id).?.voxelCenterWorld(IVec3.init(2, 0, 2));
    try w.manifolds.points.append(gpa, solved(id, on_body, 7, impulse));
    try w.manifolds.points.append(gpa, solved(kin_id, on_kin, 7, impulse));
    try run(&w, &scratch, &stats);

    try testing.expectEqual(@as(u32, 1), stats.impact_sites);
    try testing.expect(!w.bodies.get(id).?.asleep);
    try testing.expect(!w.bodies.get(id).?.settled);
    try testing.expect(!w.bodies.get(kin_id).?.dirty);
}

test "the ground plane is not a body, and the impacting body still breaks" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .dynamic, 9, material.concrete);
    const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(4, 0, 4));

    var stats: Stats = .{};
    try w.manifolds.points.append(gpa, solved(id, at, 9, impulseFor(material.concrete, 3)));
    try run(&w, &scratch, &stats);

    try testing.expectEqual(@as(u32, 1), stats.impact_sites);
    try testing.expect(stats.impact_voxels > 0);
}

test "broken material becomes rubble, and nothing but dust disappears" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .static, 19, material.concrete);
    const before = w.bodies.get(id).?.grid.solid;
    const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(10, 19, 10));

    var stats: Stats = .{};
    try w.manifolds.points.append(gpa, solved(id, at, 6, impulseFor(material.concrete, 8)));
    try run(&w, &scratch, &stats);

    try testing.expect(stats.debris_created > 0);
    try testing.expectEqual(@as(u32, 0), stats.debris_dropped);
    try testing.expect(w.bodies.get(id).?.grid.solid < before);

    var total: u64 = 0;
    var it = w.bodies.iterator();
    while (it.next()) |e| total += e.ptr.grid.solid;
    try testing.expectEqual(@as(u64, before), total + stats.dust_voxels);
}

test "rubble is dynamic, carries its material, and leaves along the normal" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .static, 19, material.concrete);
    const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(10, 19, 10));

    var stats: Stats = .{};
    try w.manifolds.points.append(gpa, solved(id, at, 6, impulseFor(material.concrete, 8)));
    try run(&w, &scratch, &stats);

    var seen: u32 = 0;
    var it = w.bodies.iterator();
    while (it.next()) |e| {
        if (e.id.eql(id)) continue;
        seen += 1;
        try testing.expectEqual(Body.Kind.dynamic, e.ptr.kind);
        try testing.expect(e.ptr.inv_mass > 0);
        try testing.expect(e.ptr.grid.solid > 0);
        try testing.expect(e.ptr.dirty);
        try testing.expect(!e.ptr.asleep);
        try testing.expect(e.ptr.vel.y > 0);
    }
    try testing.expectEqual(stats.debris_created, seen);
}

test "a chunk too small for its material is dust rather than a body" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .static, 9, material.concrete);
    const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(4, 9, 4));

    var stats: Stats = .{};
    try w.manifolds.points.append(gpa, solved(id, at, 5, impulseFor(material.concrete, 1.02)));
    try run(&w, &scratch, &stats);

    try testing.expectEqual(@as(u32, 1), stats.impact_sites);
    try testing.expectEqual(@as(u32, 0), stats.debris_created);
    try testing.expectEqual(stats.impact_voxels, stats.dust_voxels);
    try testing.expectEqual(@as(u32, 1), w.bodies.count());
}

test "rubble past the budget is deleted rather than created" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);
    const id = try addBox(&w, .static, 39, material.concrete);
    const body = w.bodies.get(id).?;

    const impulse = impulseFor(material.concrete, 8);
    var site: i32 = 0;
    while (site < 30) : (site += 1) {
        const coord = IVec3.init(@mod(site, 4) * 10 + 4, 39, @divFloor(site, 4) * 10 + 4);
        try w.manifolds.points.append(gpa, solved(id, body.voxelCenterWorld(coord), 6, impulse));
    }

    var stats: Stats = .{};
    try run(&w, &scratch, &stats);

    try testing.expectEqual(config.budget.impact_debris, stats.debris_created);
    try testing.expect(stats.debris_dropped > 0);
    try testing.expect(stats.dust_voxels > 0);
}

test "a steel lintel stands in the hole blown through the glass around it" {
    const gpa = testing.allocator;
    var w = try World.init(gpa);
    defer w.deinit();
    var scratch = try Scratch.init(gpa);
    defer scratch.deinit(gpa);

    const id = try addBox(&w, .static, 19, material.glass);
    const body = w.bodies.get(id).?;
    const lintel_x: i32 = 12;
    _ = try body.fillBox(gpa, IVec3.init(lintel_x, 0, 0), IVec3.init(lintel_x, 19, 19), material.steel);
    try body.refresh(gpa);

    var stats: Stats = .{};
    const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(10, 19, 10));
    try w.manifolds.points.append(gpa, solved(id, at, 6, impulseFor(material.glass, 40)));
    try run(&w, &scratch, &stats);

    const after = w.bodies.get(id).?;
    try testing.expect(stats.impact_voxels > 0);
    try testing.expect(!after.grid.isSolid(IVec3.init(10, 19, 10)));

    var steel_left: u32 = 0;
    var z: i32 = 0;
    while (z < 20) : (z += 1) {
        var y: i32 = 0;
        while (y < 20) : (y += 1) {
            if (after.grid.isSolid(IVec3.init(lintel_x, y, z))) steel_left += 1;
        }
    }
    try testing.expectEqual(@as(u32, 400), steel_left);
}

test "the crater a blow leaves is wider in a weaker material" {
    const gpa = testing.allocator;
    var widths: [2]u32 = undefined;

    for ([_]u8{ material.plaster, material.stone }, 0..) |mat, i| {
        var w = try World.init(gpa);
        defer w.deinit();
        var scratch = try Scratch.init(gpa);
        defer scratch.deinit(gpa);
        const id = try addBox(&w, .static, 19, mat);
        const at = w.bodies.get(id).?.voxelCenterWorld(IVec3.init(10, 19, 10));

        var stats: Stats = .{};
        try w.manifolds.points.append(gpa, solved(id, at, 6, impulseFor(material.stone, 6)));
        try run(&w, &scratch, &stats);
        widths[i] = stats.impact_voxels;
    }

    try testing.expect(widths[0] > widths[1]);
}
